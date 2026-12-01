//! One device's I/O thread, which starts its device, sends each frame's changes and puts the
//! device back.
//!
//! It waits out the driver's frame period first and only then takes the newest frame, so a
//! frame never waits a period after it was taken. It puts the device back when told to stop,
//! when the device is lost, when the start failed after a write, and when the service panics;
//! the thread keeps its driver and link in a thread-local restorer too, so a panic hook running
//! on this thread can still put the device back, or say that it could not.

use std::cell::RefCell;
use std::fmt::Display;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use aurion_drivers::{Driver, Encoder, FrameError};
use aurion_hal::link::{Link, Paced};
use aurion_proto::{DeviceId, Fault};

use crate::mailbox::{Ending, Mailbox, Take};
use crate::{Core, Touched, Unstarted, report};

/// Puts one thread's device back and records how its thread ended.
type Restorer = Box<dyn FnMut()>;

thread_local! {
    /// Puts this thread's device back, when this is a device thread; for the panic hook.
    static RESTORE: RefCell<Option<Restorer>> = const { RefCell::new(None) };
}

/// Puts this thread's device back if it has one and is not mid-transfer, and records how its
/// thread ended; for the panic hook.
pub(crate) fn restore_here() {
    let restored = RESTORE.try_with(|slot| {
        if let Ok(mut held) = slot.try_borrow_mut()
            && let Some(restore) = held.as_mut()
        {
            restore();
        }
    });
    if restored.is_err() {
        report(&"a panic came while this thread was ending; its device was not put back");
    }
}

/// Where a device thread reports to: its device, the service, its mailbox and the start line.
#[derive(Debug)]
pub(crate) struct Seat {
    /// The device.
    pub(crate) id: DeviceId,
    /// The device's name, for messages.
    pub(crate) name: String,
    /// The service, told of a fault.
    pub(crate) core: Arc<Core>,
    /// The frames for the device.
    pub(crate) mailbox: Arc<Mailbox>,
    /// Where the thread says it has started or failed to.
    pub(crate) started: Sender<DeviceId>,
}

impl Seat {
    /// Tells the start line this device has answered; the watchdog may have given up on it,
    /// which changes nothing here.
    fn answer(&self) {
        if self.started.send(self.id).is_err() {
            report(&format!("{}: answered after the start wait", self.name));
        }
    }

    /// Says the device did not start, for `fault` because of `why`, before anything that
    /// changes it was sent; its thread ends.
    pub(crate) fn untouched(&self, fault: Fault, why: &dyn Display) {
        report(&format!("{}: {fault}: {why}", self.name));
        self.core.model.fault(self.id, fault, why.to_string());
        self.answer();
        self.mailbox.end(Ending::Untouched);
    }
}

/// A driver and the link it sends through.
struct Driven<D: Driver, L> {
    /// The driver with the frame last sent.
    encoder: Encoder<D>,
    /// The device.
    link: Paced<L>,
}

impl<D: Driver, L: Link<Packet = D::Packet>> Driven<D, L>
where
    L::Error: Display,
{
    /// Sends the packets that put the device back; returns how that went.
    fn restore(&mut self, name: &str) -> Ending {
        let packets = self.encoder.restore();
        match self.link.send_frame(packets) {
            Ok(()) => Ending::PutBack,
            Err(why) => {
                report(&format!("{name}: putting it back failed: {why}"));
                Ending::NotPutBack
            }
        }
    }
}

/// Starts the device of `seat` over `link` with `start`, then drives it with `driver` until
/// told to stop or the device is lost, and puts it back.
pub(crate) fn drive<D, L>(
    seat: &Seat,
    (driver, link): (D, Paced<L>),
    start: impl FnOnce(&mut Paced<L>) -> Result<(), Unstarted>,
) where
    D: Driver + 'static,
    L: Link<Packet = D::Packet> + 'static,
    L::Error: Display,
{
    let shared = Rc::new(RefCell::new(Driven {
        encoder: Encoder::new(driver),
        link,
    }));
    let held = Rc::clone(&shared);
    let (name, mailbox) = (seat.name.clone(), Arc::clone(&seat.mailbox));
    RESTORE.with_borrow_mut(|slot| {
        *slot = Some(Box::new(move || {
            let ending = held.try_borrow_mut().map_or_else(
                |_| {
                    report(&format!(
                        "{name}: a panic came mid-transfer; it was not put back"
                    ));
                    Ending::NotPutBack
                },
                |mut driven| driven.restore(&name),
            );
            mailbox.end(ending);
        }));
    });
    let started = shared
        .try_borrow_mut()
        .map_err(|_| Unstarted {
            fault: Fault::NotOpened,
            cause: "the device was in use on its own thread".to_owned(),
            touched: Touched::Nothing,
        })
        .and_then(|mut driven| start(&mut driven.link));
    let lost = match started {
        Ok(()) => {
            seat.answer();
            run(seat, &shared)
        }
        Err(unstarted) => {
            report(&format!(
                "{}: {}: {}",
                seat.name, unstarted.fault, unstarted.cause
            ));
            seat.core
                .model
                .fault(seat.id, unstarted.fault, unstarted.cause);
            seat.answer();
            if unstarted.touched == Touched::Nothing {
                RESTORE.with_borrow_mut(|slot| *slot = None);
                seat.mailbox.end(Ending::Untouched);
                return;
            }
            None
        }
    };
    RESTORE.with_borrow_mut(|slot| *slot = None);
    let ending = shared
        .try_borrow_mut()
        .map_or(Ending::NotPutBack, |mut driven| driven.restore(&seat.name));
    if let Some(cause) = lost {
        seat.core.model.fault(seat.id, Fault::Lost, cause);
    }
    seat.mailbox.end(ending);
}

/// Shows each frame the mailbox gives, a frame period apart, until a stop or a lost device;
/// returns the cause when the device was lost.
fn run<D, L>(seat: &Seat, driven: &RefCell<Driven<D, L>>) -> Option<String>
where
    D: Driver,
    L: Link<Packet = D::Packet>,
    L::Error: Display,
{
    let mut refused = false;
    loop {
        let Ok(mut held) = driven.try_borrow_mut() else {
            return None;
        };
        let Driven { encoder, link } = &mut *held;
        let turn = link.turn();
        let frame = match seat.mailbox.take() {
            Take::Stop => return None,
            Take::Frame(frame) => frame,
        };
        match encoder.encode(&frame) {
            Ok(None) => {}
            Ok(Some(pending)) => match turn.send(pending.packets()) {
                Ok(()) => pending.commit(),
                Err(why) => {
                    report(&format!("{}: {}: {why}", seat.name, Fault::Lost));
                    return Some(why.to_string());
                }
            },
            Err(why) => refuse(seat, why, &mut refused),
        }
    }
}

/// Reports once that a frame did not fit the driver.
fn refuse(seat: &Seat, why: FrameError, refused: &mut bool) {
    if !*refused {
        *refused = true;
        report(&format!("{}: a frame was not sent: {why}", seat.name));
    }
}
