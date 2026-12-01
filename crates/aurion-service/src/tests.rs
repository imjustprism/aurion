//! The whole path on a recording link, from a command to the bytes on the wire.
//!
//! A command changes the model, the engine renders and reduces, the driver diffs, and the link
//! records the bytes; then a stop, a lost device and a panic each put the device back, and the
//! count of devices not put back is true.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use aurion_core::{
    EffectKind, EffectParams, Hz, I2cAddress, Lighting, Param, Rgb8, SmbusByteWrite,
};
use aurion_drivers::sapphire_nitro_glow_v3::{
    Card, ExternalControl, Mode, NitroState, PACING, RawBrightness,
};
use aurion_engine::render::Renderer;
use aurion_hal::link::{Link, Paced};
use aurion_hal::pacing::Stopwatch;
use aurion_proto::{
    Command, Control, Device, DeviceId, DeviceKind, DeviceList, Fault, Reach, Target, Topology,
    Unit, Zone,
};

use crate::device::{Seat, drive};
use crate::fleet::Output;
use crate::mailbox::Mailbox;
use crate::{Core, engine, shutdown};

/// How long a test waits for the device thread before it fails.
const PATIENCE: Duration = Duration::from_secs(5);

/// The card's state before Aurion wrote anything: rainbow, a blue colour, brightness 4.
const BEFORE: NitroState = NitroState {
    mode: Mode::Rainbow,
    external: ExternalControl::Off,
    colour: Rgb8::new(0x00, 0x0C, 0xFF),
    brightness: RawBrightness(0x04),
};

/// The register writes that put the card back in [`BEFORE`]: its colour, flag and mode.
const RESTORE: [(u8, u8); 5] = [
    (0x1A, 0x00),
    (0x1B, 0x0C),
    (0x1C, 0xFF),
    (0x0F, 0x00),
    (0x10, 0x00),
];

/// Each write as register and value, and the bell rung on each.
type Seen = (Mutex<Vec<(u8, u8)>>, Condvar);

/// The writes the recording link saw.
#[derive(Clone, Debug, Default)]
struct Wire(Arc<Seen>);

impl Wire {
    /// Waits until at least `count` writes came, then returns them all as register, value.
    fn wait_for(&self, count: usize) -> Vec<(u8, u8)> {
        let (seen, bell) = &*self.0;
        let seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        bell.wait_timeout_while(seen, PATIENCE, |seen| seen.len() < count)
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .clone()
    }
}

/// What the recording link does with a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plug {
    /// Every write is taken.
    In,
    /// Every write fails, as for a device gone.
    Out,
    /// The write to the blue register panics, as a bug mid-transfer would.
    Panics,
}

/// A link that records every write, and fails or panics as its plug says.
#[derive(Debug)]
struct Recording {
    /// The writes seen.
    wire: Wire,
    /// What it does with a write.
    plug: Plug,
}

impl Link for Recording {
    type Packet = SmbusByteWrite;
    type Error = &'static str;

    #[expect(
        clippy::panic_in_result_fn,
        reason = "the panicking plug stands for a bug inside a transfer"
    )]
    fn send(&mut self, packet: &SmbusByteWrite) -> Result<(), &'static str> {
        if packet.address != I2cAddress(0x28) {
            return Err("a write to another address");
        }
        let (seen, bell) = &*self.wire.0;
        seen.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((packet.register.0, packet.value));
        bell.notify_all();
        match self.plug {
            Plug::Out => Err("unplugged"),
            Plug::Panics if packet.register.0 == 0x1C => panic!("a bug mid-transfer"),
            Plug::In | Plug::Panics => Ok(()),
        }
    }
}

/// Returns solid `colour` at full brightness.
fn solid(colour: Rgb8) -> Lighting {
    Lighting {
        params: EffectParams {
            colour,
            ..EffectParams::for_effect(EffectKind::Solid)
        },
        ..Lighting::of(EffectKind::Solid)
    }
}

/// Returns the core of a service of one card, one unit, lit solid white.
///
/// # Panics
///
/// Never: one device has no duplicate id.
fn one_card() -> Arc<Core> {
    let card = Device::new(
        DeviceId::new(1),
        "Card".to_owned(),
        "Test".to_owned(),
        DeviceKind::Graphics,
        Control::Driven(solid(Rgb8::new(255, 255, 255))),
    )
    .with_reach(Reach::OneColourPer(Unit::Card))
    .with_zone(Zone::new("Card".to_owned(), Topology::Single));
    Core::new(DeviceList::new(vec![card]).unwrap())
}

/// A card driven on its own thread through a recording link.
struct Rig {
    /// The service.
    core: Arc<Core>,
    /// The card's mailbox.
    output: Output,
    /// What the link saw.
    wire: Wire,
    /// The card's thread.
    thread: JoinHandle<()>,
    /// Where the thread said it started.
    _started: Receiver<DeviceId>,
}

/// Returns a card driven on its own thread through a link `plug`ged as said.
///
/// # Panics
///
/// When the thread cannot start.
fn rig(plug: Plug) -> Rig {
    let core = one_card();
    let mailbox = Arc::new(Mailbox::default());
    let output = Output {
        id: DeviceId::new(1),
        mailbox: Arc::clone(&mailbox),
        rate: Hz::clamped(10),
    };
    core.fleet.put(output.clone());
    let wire = Wire::default();
    let (started, answers) = mpsc::channel();
    let seat = Seat {
        id: DeviceId::new(1),
        name: "Test card".to_owned(),
        core: Arc::clone(&core),
        mailbox,
        started,
    };
    let link = Recording {
        wire: wire.clone(),
        plug,
    };
    let thread = thread::spawn(move || {
        drive(&seat, (Card::new(BEFORE), Paced::new(link, PACING)), |_| {
            Ok(())
        });
    });
    Rig {
        core,
        output,
        wire,
        thread,
        _started: answers,
    }
}

impl Rig {
    /// Renders the model's state as the engine does and hands the card its frame.
    fn frame(&self, renderer: &mut Renderer) {
        let (_, shared) = self.core.model.snapshot();
        let mut list = (*shared).clone();
        let shown = [DeviceId::new(1)];
        engine::publish(
            renderer,
            (&mut list, &shown),
            Duration::ZERO,
            std::slice::from_ref(&self.output),
        );
    }

    /// Sets the card's colour through a command, as a client would.
    ///
    /// # Panics
    ///
    /// When the model refuses it.
    fn colour(&self, colour: Rgb8) {
        let command = Command::SetParam {
            target: Target::Device(DeviceId::new(1)),
            param: Param::Colour(colour),
        };
        self.core.model.apply(&command).unwrap();
    }

    /// Waits until the card's thread took the frame waiting for it.
    ///
    /// # Panics
    ///
    /// When it does not within [`PATIENCE`].
    fn taken(&self) {
        let clock = Stopwatch::start();
        while self.output.mailbox.holds_frame() {
            assert!(
                clock.elapsed() < PATIENCE,
                "the card's thread took no frame"
            );
            thread::yield_now();
        }
    }
}

/// Checks the whole path in written-out bytes.
///
/// The start colour, white, goes out as custom mode and the balanced `0F 19 FF`; a command to
/// red sends only the three colour registers, red balanced to `0F 00 00`; the same frame again
/// sends nothing; and a stop puts back the colour, flag and mode read before.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_command_reaches_the_card_as_bytes() {
    let rig = rig(Plug::In);
    let mut renderer = Renderer::default();
    rig.frame(&mut renderer);
    let start = [
        (0x0F, 0x00),
        (0x10, 0x06),
        (0x1A, 0x0F),
        (0x1B, 0x19),
        (0x1C, 0xFF),
    ];
    assert_eq!(rig.wire.wait_for(5), start);
    rig.colour(Rgb8::new(255, 0, 0));
    rig.frame(&mut renderer);
    rig.taken();
    rig.frame(&mut renderer);
    rig.taken();
    rig.output.mailbox.stop();
    assert!(rig.output.mailbox.wait_end(PATIENCE).is_some());
    rig.thread.join().unwrap();
    let mut expected = start.to_vec();
    expected.extend([(0x1A, 0x0F), (0x1B, 0x00), (0x1C, 0x00)]);
    expected.extend(RESTORE);
    assert_eq!(rig.wire.wait_for(expected.len()), expected);
}

/// Checks that the thread waits out the frame period before it takes a frame: a frame put in
/// during the period stays in the slot, a newer one replaces it, and only the newer is sent.
///
/// # Panics
///
/// When the check fails.
#[test]
fn the_newest_frame_after_the_period_is_sent() {
    let rig = rig(Plug::In);
    let mut renderer = Renderer::default();
    rig.frame(&mut renderer);
    assert_eq!(rig.wire.wait_for(5).len(), 5);
    rig.colour(Rgb8::new(255, 0, 0));
    rig.frame(&mut renderer);
    let clock = Stopwatch::start();
    while clock.elapsed() < Duration::from_millis(10) {
        thread::yield_now();
    }
    assert!(rig.output.mailbox.holds_frame(), "red waits for the period");
    rig.colour(Rgb8::new(0, 255, 0));
    rig.frame(&mut renderer);
    assert_eq!(rig.wire.wait_for(8).len(), 8);
    rig.output.mailbox.stop();
    rig.thread.join().unwrap();
    let mut expected = vec![
        (0x0F, 0x00),
        (0x10, 0x06),
        (0x1A, 0x0F),
        (0x1B, 0x19),
        (0x1C, 0xFF),
    ];
    expected.extend([(0x1A, 0x00), (0x1B, 0x19), (0x1C, 0x00)]);
    expected.extend(RESTORE);
    assert_eq!(
        rig.wire.wait_for(13),
        expected,
        "green follows white; red is never sent"
    );
}

/// Checks that a write that fails marks the card lost, ends its thread and still tries to
/// put it back.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_lost_card_is_faulted_and_put_back() {
    let rig = rig(Plug::Out);
    rig.frame(&mut Renderer::default());
    assert!(rig.output.mailbox.wait_end(PATIENCE).is_some());
    rig.thread.join().unwrap();
    assert_eq!(rig.wire.wait_for(2), [(0x0F, 0x00), (0x1A, 0x00)]);
    let (_, list) = rig.core.model.snapshot();
    assert_eq!(
        list.get(DeviceId::new(1)).unwrap().control,
        Control::Faulted {
            fault: Fault::Lost,
            lighting: solid(Rgb8::new(255, 255, 255)),
        }
    );
    assert_eq!(rig.core.stop.stop_devices(Duration::ZERO), 1);
}

/// Checks that a panic on another thread asks the service to stop and has the card put back
/// before the hook returns.
///
/// # Panics
///
/// When the check fails, and once on purpose on its own thread.
#[test]
fn a_panic_puts_the_card_back() {
    let rig = rig(Plug::In);
    rig.frame(&mut Renderer::default());
    assert_eq!(rig.wire.wait_for(5).len(), 5);
    shutdown::on_panic(Arc::clone(&rig.core.stop));
    let panicked = thread::spawn(|| panic!("a test panic")).join();
    assert!(panicked.is_err());
    assert!(rig.core.stop.asked());
    assert!(rig.output.mailbox.wait_end(Duration::ZERO).is_some());
    rig.thread.join().unwrap();
    assert_eq!(rig.wire.wait_for(10)[5..], RESTORE);
    assert_eq!(rig.core.stop.stop_devices(Duration::ZERO), 0);
}

/// Checks that a panic inside a transfer, which leaves the card changed and its link in use,
/// is counted as a device not put back.
///
/// # Panics
///
/// When the check fails, and once on purpose on the card's thread.
#[test]
fn a_panic_mid_transfer_is_counted() {
    let rig = rig(Plug::Panics);
    shutdown::on_panic(Arc::clone(&rig.core.stop));
    rig.frame(&mut Renderer::default());
    assert!(rig.thread.join().is_err());
    assert_eq!(rig.core.stop.stop_devices(Duration::from_millis(100)), 1);
}

/// Checks that stopping counts a device whose thread did not end, and the stop's phases.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_stop_counts_devices_left_running() {
    let core = one_card();
    let stuck = Arc::new(Mailbox::default());
    core.fleet.put(Output {
        id: DeviceId::new(1),
        mailbox: Arc::clone(&stuck),
        rate: Hz::clamped(10),
    });
    assert_eq!(core.stop.stop_devices(Duration::from_millis(10)), 1);
    stuck.end(crate::mailbox::Ending::Untouched);
    assert_eq!(core.stop.stop_devices(Duration::from_millis(10)), 0);
    core.stop.ask();
    core.stop.wait_asked();
    assert!(!core.stop.wait_done(Duration::ZERO));
    core.stop.finish();
    assert!(core.stop.wait_done(Duration::ZERO));
}
