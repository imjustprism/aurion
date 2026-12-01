//! One device's I/O thread, which sends each frame's changes and puts its device back.
//!
//! It takes the newest frame from its mailbox and sends what changed; it puts the device back
//! in its defined state when told to stop, when the device is lost, and when the service
//! panics.
//!
//! The thread keeps its driver and link in a thread-local restorer as well, so a panic hook
//! running on this thread can still put the device back.

use std::cell::RefCell;
use std::fmt::Display;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use aurion_drivers::{Driver, Encoder, UnitColours};
use aurion_hal::link::{Link, Paced};
use aurion_proto::{Device, DeviceId, Fault};

use crate::mailbox::{Mailbox, Take};
use crate::model::Model;
use crate::report;

/// Puts one thread's device back and records its thread as ended.
type Restorer = Box<dyn FnMut()>;

/// Opens, starts and drives one device on its own thread.
type Opener = Box<dyn FnOnce(&Seat) + Send>;

thread_local! {
    /// Puts this thread's device back, when this is a device thread; for the panic hook.
    static RESTORE: RefCell<Option<Restorer>> = const { RefCell::new(None) };
}

/// Puts this thread's device back if it has one and is not mid-transfer, then records its
/// thread as ended; for the panic hook.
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

/// A device found, and how its thread starts and drives it.
pub(crate) struct Candidate {
    /// The device as the service lists it.
    pub(crate) device: Device,
    /// Opens, starts and drives the device on its own thread.
    pub(crate) open: Opener,
}

impl std::fmt::Debug for Candidate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Candidate")
            .field("device", &self.device)
            .finish_non_exhaustive()
    }
}

/// Where a device thread reports to: its device, the model, its mailbox and the start line.
#[derive(Debug)]
pub(crate) struct Seat {
    /// The device.
    pub(crate) id: DeviceId,
    /// The device's name, for messages.
    pub(crate) name: String,
    /// The service's state, told of a fault.
    pub(crate) model: Arc<Model>,
    /// The frames for the device.
    pub(crate) mailbox: Arc<Mailbox>,
    /// Where the thread says it has started or failed to.
    pub(crate) started: Sender<DeviceId>,
}

impl Seat {
    /// Says the device started and is ready for frames.
    pub(crate) fn ready(&self) {
        self.answer();
    }

    /// Says the device could not start for `fault`, because of `why`; its thread ends.
    pub(crate) fn fail(&self, fault: Fault, why: &dyn Display) {
        report(&format!("{}: {fault}: {why}", self.name));
        self.model.fault(self.id, fault, why.to_string());
        self.answer();
        self.mailbox.finish();
    }

    /// Tells the start line this device has answered; the main thread may have stopped
    /// listening, which changes nothing here.
    fn answer(&self) {
        if self.started.send(self.id).is_err() {
            report(&format!(
                "{}: started after the service gave up on it",
                self.name
            ));
        }
    }
}

/// A driver and the link it sends through.
struct Driven<D: Driver, L> {
    /// The driver with the frame last sent.
    encoder: Encoder<D>,
    /// The device.
    link: Paced<L>,
}

/// Why a frame was not shown.
enum Unshown<E> {
    /// The frame does not fit the driver; a bug, reported once.
    Refused(aurion_drivers::FrameError),
    /// A transfer failed: the device is lost.
    Lost(E),
}

impl<D: Driver, L: Link<Packet = D::Packet>> Driven<D, L> {
    /// Sends what `frame` changes, and records it once every packet went.
    ///
    /// # Errors
    ///
    /// [`Unshown::Refused`] for a frame of the wrong size, [`Unshown::Lost`] for a failed
    /// transfer.
    fn show(&mut self, frame: &UnitColours) -> Result<(), Unshown<L::Error>> {
        let Some(pending) = self.encoder.encode(frame).map_err(Unshown::Refused)? else {
            return Ok(());
        };
        self.link
            .send_frame(pending.packets())
            .map_err(Unshown::Lost)?;
        pending.commit();
        Ok(())
    }

    /// Sends the packets that put the device back.
    ///
    /// # Errors
    ///
    /// The link's error for the first packet that failed.
    fn restore(&mut self) -> Result<(), L::Error> {
        let packets = self.encoder.restore();
        self.link.send_frame(packets)
    }
}

/// Drives the device of `seat` with `driver` over `link` until told to stop or the device is
/// lost, then puts it back and ends the thread.
pub(crate) fn drive<D, L>(seat: &Seat, driver: D, link: Paced<L>)
where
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
            if let Ok(mut driven) = held.try_borrow_mut()
                && let Err(why) = driven.restore()
            {
                report(&format!("{name}: putting it back failed: {why}"));
            }
            mailbox.finish();
        }));
    });
    let lost = run(seat, &shared);
    RESTORE.with_borrow_mut(|slot| *slot = None);
    if let Ok(mut driven) = shared.try_borrow_mut()
        && let Err(why) = driven.restore()
    {
        report(&format!("{}: putting it back failed: {why}", seat.name));
    }
    if lost {
        seat.model
            .fault(seat.id, Fault::Lost, "a transfer failed".to_owned());
    }
    seat.mailbox.finish();
}

/// Shows each frame the mailbox gives until a stop or a lost device; returns whether the
/// device was lost.
fn run<D, L>(seat: &Seat, driven: &RefCell<Driven<D, L>>) -> bool
where
    D: Driver,
    L: Link<Packet = D::Packet>,
    L::Error: Display,
{
    let mut refused = false;
    loop {
        let frame = match seat.mailbox.take() {
            Take::Stop => return false,
            Take::Frame(frame) => frame,
        };
        let Ok(mut held) = driven.try_borrow_mut() else {
            return false;
        };
        match held.show(&frame) {
            Err(Unshown::Lost(why)) => {
                report(&format!("{}: {}: {why}", seat.name, Fault::Lost));
                return true;
            }
            Err(Unshown::Refused(why)) if !refused => {
                refused = true;
                report(&format!("{}: a frame was not sent: {why}", seat.name));
            }
            Ok(()) | Err(Unshown::Refused(_)) => {}
        }
    }
}
