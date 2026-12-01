//! The whole path on a recording link, from a command to the bytes on the wire.
//!
//! A command changes the model, the engine renders and reduces, the driver diffs, and the link
//! records the bytes; then a stop, a lost device and a panic each put the device back.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use aurion_core::{EffectKind, EffectParams, I2cAddress, Lighting, Param, Rgb8, SmbusByteWrite};
use aurion_drivers::sapphire_nitro_glow_v3::{
    Card, ExternalControl, Mode, NitroState, PACING, RawBrightness,
};
use aurion_engine::render::Renderer;
use aurion_hal::link::{Link, Paced};
use aurion_hal::pacing::Stopwatch;
use aurion_proto::{
    Command, Control, Device, DeviceKind, DeviceList, Reach, Target, Topology, Unit, Zone,
};

use super::*;

/// How long a test waits for the device thread before it fails.
const PATIENCE: Duration = Duration::from_secs(5);

/// The card's state before Aurion wrote anything: rainbow, a blue colour, brightness 4.
const BEFORE: NitroState = NitroState {
    mode: Mode::Rainbow,
    external: ExternalControl::Off,
    colour: Rgb8::new(0x00, 0x0C, 0xFF),
    brightness: RawBrightness(0x04),
};

/// Each write as register and value, and the bell rung on each.
type Seen = (Mutex<Vec<(u8, u8)>>, Condvar);

/// The writes the recording link saw.
#[derive(Clone, Debug, Default)]
struct Wire(Arc<Seen>);

/// Whether the recording link takes writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plug {
    /// Every write is taken.
    In,
    /// Every write fails, as for a device gone.
    Out,
}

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

/// A link that records every write, and fails each one while unplugged.
#[derive(Debug)]
struct Recording {
    /// The writes seen.
    wire: Wire,
    /// Whether writes are taken.
    plug: Plug,
}

impl Link for Recording {
    type Packet = SmbusByteWrite;
    type Error = &'static str;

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
            Plug::In => Ok(()),
            Plug::Out => Err("unplugged"),
        }
    }
}

/// Returns solid white at full brightness.
fn white() -> Lighting {
    Lighting {
        params: EffectParams {
            colour: Rgb8::new(255, 255, 255),
            ..EffectParams::for_effect(EffectKind::Solid)
        },
        ..Lighting::of(EffectKind::Solid)
    }
}

/// Returns the model of one card, one unit, lit solid white.
///
/// # Panics
///
/// Never: one device has no duplicate id.
fn one_card() -> Arc<Model> {
    let card = Device::new(
        DeviceId::new(1),
        "Card".to_owned(),
        "Test".to_owned(),
        DeviceKind::Graphics,
        Control::Driven(white()),
    )
    .with_reach(Reach::OneColourPer(Unit::Card))
    .with_zone(Zone::new("Card".to_owned(), Topology::Single));
    Arc::new(Model::new(DeviceList::new(vec![card]).unwrap()))
}

/// A card driven on its own thread through a recording link.
struct Rig {
    /// The service's state.
    model: Arc<Model>,
    /// The card's mailbox.
    output: Output,
    /// What the link saw.
    wire: Wire,
    /// The card's thread.
    thread: JoinHandle<()>,
    /// Where the thread said it started.
    _started: Receiver<DeviceId>,
}

/// Returns a card driven on its own thread through a link `plug`ged in or out.
///
/// # Panics
///
/// When the thread cannot start.
fn rig(plug: Plug) -> Rig {
    let model = one_card();
    let mailbox = Arc::new(Mailbox::default());
    let wire = Wire::default();
    let (started, answers) = mpsc::channel();
    let seat = Seat {
        id: DeviceId::new(1),
        name: "Test card".to_owned(),
        model: Arc::clone(&model),
        mailbox: Arc::clone(&mailbox),
        started,
    };
    let link = Recording {
        wire: wire.clone(),
        plug,
    };
    let thread = thread::spawn(move || {
        device::drive(&seat, Card::new(BEFORE), Paced::new(link, PACING));
    });
    Rig {
        model,
        output: Output {
            id: DeviceId::new(1),
            mailbox,
        },
        wire,
        thread,
        _started: answers,
    }
}

impl Rig {
    /// Renders the model's state as the engine does and hands the card its frame.
    fn frame(&self, renderer: &mut Renderer) {
        let (_, mut list) = self.model.snapshot();
        let shown = [DeviceId::new(1)];
        engine::publish(
            renderer,
            (&mut list, &shown),
            Duration::ZERO,
            std::slice::from_ref(&self.output),
        );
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
    let red = Command::SetParam {
        target: Target::Device(DeviceId::new(1)),
        param: Param::Colour(Rgb8::new(255, 0, 0)),
    };
    assert!(rig.model.apply(&red).is_ok());
    rig.frame(&mut renderer);
    rig.taken();
    rig.frame(&mut renderer);
    rig.taken();
    rig.output.mailbox.stop();
    assert!(rig.output.mailbox.wait_finished(PATIENCE));
    rig.thread.join().unwrap();
    let mut expected = start.to_vec();
    expected.extend([(0x1A, 0x0F), (0x1B, 0x00), (0x1C, 0x00)]);
    expected.extend([
        (0x1A, 0x00),
        (0x1B, 0x0C),
        (0x1C, 0xFF),
        (0x0F, 0x00),
        (0x10, 0x00),
    ]);
    assert_eq!(rig.wire.wait_for(expected.len()), expected);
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
    assert!(rig.output.mailbox.wait_finished(PATIENCE));
    rig.thread.join().unwrap();
    assert_eq!(rig.wire.wait_for(2), [(0x0F, 0x00), (0x1A, 0x00)]);
    let (_, list) = rig.model.snapshot();
    assert_eq!(
        list.get(DeviceId::new(1)).unwrap().control,
        Control::Faulted {
            fault: Fault::Lost,
            lighting: white(),
        }
    );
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
    let stop = Arc::new(Shutdown::new(vec![Arc::clone(&rig.output.mailbox)]));
    shutdown::on_panic(Arc::clone(&stop));
    let panicked = thread::spawn(|| panic!("a test panic")).join();
    assert!(panicked.is_err());
    assert!(stop.asked());
    assert!(rig.output.mailbox.wait_finished(Duration::ZERO));
    rig.thread.join().unwrap();
    let restore = [
        (0x1A, 0x00),
        (0x1B, 0x0C),
        (0x1C, 0xFF),
        (0x0F, 0x00),
        (0x10, 0x00),
    ];
    assert_eq!(rig.wire.wait_for(10)[5..], restore);
}

/// Checks that stopping waits for every device and counts the ones that did not end.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_stop_counts_devices_left_running() {
    let stuck = Arc::new(Mailbox::default());
    let stop = Shutdown::new(vec![Arc::clone(&stuck)]);
    assert_eq!(stop.stop_devices(Duration::from_millis(10)), 1);
    stuck.finish();
    assert_eq!(stop.stop_devices(Duration::from_millis(10)), 0);
    stop.ask();
    stop.wait_asked();
    assert!(!stop.wait_done(Duration::ZERO));
    stop.finish();
    assert!(stop.wait_done(Duration::ZERO));
}
