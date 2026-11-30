//! Device protocols for Aurion: pure packet encoders and reply parsers.
//!
//! Nothing here does I/O. Each module owns one device family: its id table,
//! its limits as consts, and functions from typed values to the exact bytes the
//! device takes. `aurion-hal` moves those bytes. Every protocol fact cites its
//! source in `docs/protocols/`.
//!
//! A family Aurion drives implements [`Driver`]: the units it lights one colour each, how fast
//! it takes writes, the packets that show a frame of unit colours, and the packets that put it
//! back in a defined state. An [`Encoder`] keeps the frame last sent and asks a driver only for
//! the units that changed.

use aurion_core::{Pacing, Rgb8};
use thiserror::Error;

pub mod gigabyte_it57xx;
pub mod lianli_ene6k77;
pub mod sapphire_nitro_glow_v3;

/// The most units a driver lights: past the four ports of an SL-Infinity hub.
pub const MAX_UNITS: usize = 8;

/// One colour per unit a device lights (a port, a header, a whole card), unit 0 first; held
/// without allocating.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnitColours {
    /// The units held, `0..=MAX_UNITS`.
    len: usize,
    /// Each unit's colour, black past `len`.
    colours: [Rgb8; MAX_UNITS],
}

impl UnitColours {
    /// Returns `colours`, one per unit, or `None` when there are more than [`MAX_UNITS`].
    #[must_use]
    pub fn new(colours: &[Rgb8]) -> Option<Self> {
        let mut held = [Rgb8::BLACK; MAX_UNITS];
        held.get_mut(..colours.len())?.copy_from_slice(colours);
        Some(Self {
            len: colours.len(),
            colours: held,
        })
    }

    /// Returns `count` units of `colour`, held at [`MAX_UNITS`].
    #[must_use]
    pub fn all(colour: Rgb8, count: usize) -> Self {
        Self {
            len: count.min(MAX_UNITS),
            colours: [colour; MAX_UNITS],
        }
    }

    /// Returns each unit's colour, unit 0 first.
    #[must_use]
    pub fn colours(&self) -> &[Rgb8] {
        self.colours.get(..self.len).unwrap_or_default()
    }
}

/// A device family Aurion drives one colour per unit.
pub trait Driver {
    /// One transfer to the device: a HID report, or an SMBus write.
    type Packet: Copy;
    /// The units the device lights one colour each.
    const UNITS: usize;
    /// How fast the device takes writes; the transport enforces it.
    const PACING: Pacing;

    /// Appends to `out` the packets that show `frame`, given what was last sent: every unit
    /// when `sent` is `None`, else only the units whose colour differs. Both hold
    /// [`Self::UNITS`] colours.
    fn encode(&self, sent: Option<&UnitColours>, frame: &UnitColours, out: &mut Vec<Self::Packet>);

    /// Appends to `out` the packets that put the device back in its defined state.
    fn restore(&self, out: &mut Vec<Self::Packet>);
}

/// Why a frame was not encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum FrameError {
    /// The frame holds another number of units than the driver lights.
    #[error("frame of {got} units for a device of {expected}")]
    WrongUnits {
        /// The driver's units.
        expected: usize,
        /// The frame's.
        got: usize,
    },
}

/// A driver with the frame last sent to its device, so it sends only what changed.
#[derive(Debug)]
pub struct Encoder<D: Driver> {
    /// The device's protocol.
    driver: D,
    /// The frame the device was last confirmed to have taken, `None` before the first.
    sent: Option<UnitColours>,
    /// The packets of the frame being sent, kept so a frame allocates nothing.
    packets: Vec<D::Packet>,
}

/// The packets of a frame not yet confirmed sent; [`Pending::commit`] records the frame as
/// the device's, and dropping it records nothing, so the next frame is diffed against what the
/// device last took.
#[derive(Debug)]
#[must_use = "a frame is only recorded as sent by commit"]
pub struct Pending<'a, P> {
    /// The packets to send, in order.
    packets: &'a [P],
    /// Where the frame goes once sent.
    sent: &'a mut Option<UnitColours>,
    /// The frame.
    frame: UnitColours,
}

impl<P> Pending<'_, P> {
    /// Returns the packets to send, in order.
    #[must_use]
    pub const fn packets(&self) -> &[P] {
        self.packets
    }

    /// Records the frame as the one the device has, once every packet was sent.
    pub fn commit(self) {
        *self.sent = Some(self.frame);
    }
}

/// The packets a frame needs: none when the device already shows it.
pub type Encoded<'a, P> = Option<Pending<'a, P>>;

impl<D: Driver> Encoder<D> {
    /// Returns an encoder for `driver` that has sent nothing yet.
    pub fn new(driver: D) -> Self {
        Self {
            driver,
            sent: None,
            packets: Vec::new(),
        }
    }

    /// Returns the packets that show `frame`, or `None` when the device already shows it.
    ///
    /// # Errors
    ///
    /// [`FrameError::WrongUnits`] when `frame` does not hold one colour per unit.
    pub fn encode(&mut self, frame: &UnitColours) -> Result<Encoded<'_, D::Packet>, FrameError> {
        let got = frame.colours().len();
        if got != D::UNITS {
            return Err(FrameError::WrongUnits {
                expected: D::UNITS,
                got,
            });
        }
        if self.sent.as_ref() == Some(frame) {
            return Ok(None);
        }
        self.packets.clear();
        self.driver
            .encode(self.sent.as_ref(), frame, &mut self.packets);
        Ok(Some(Pending {
            packets: &self.packets,
            sent: &mut self.sent,
            frame: *frame,
        }))
    }

    /// Returns the packets that put the device back in its defined state; what the device shows
    /// afterwards is no longer known, so the next frame is sent whole.
    pub fn restore(&mut self) -> &[D::Packet] {
        self.sent = None;
        self.packets.clear();
        self.driver.restore(&mut self.packets);
        &self.packets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurion_core::Hz;
    use std::time::Duration;

    /// A driver of two units whose packets are `(unit, red)`, and whose restore is `(9, 0)`.
    #[derive(Debug)]
    struct Two;

    impl Driver for Two {
        type Packet = (usize, u8);
        const UNITS: usize = 2;
        const PACING: Pacing = Pacing {
            max_rate: Hz::clamped(1),
            min_gap: Duration::ZERO,
        };

        fn encode(
            &self,
            sent: Option<&UnitColours>,
            frame: &UnitColours,
            out: &mut Vec<(usize, u8)>,
        ) {
            for (unit, colour) in frame.colours().iter().enumerate() {
                if sent.and_then(|sent| sent.colours().get(unit)) != Some(colour) {
                    out.push((unit, colour.r));
                }
            }
        }

        fn restore(&self, out: &mut Vec<(usize, u8)>) {
            out.push((9, 0));
        }
    }

    /// Returns two units with red `a` and `b`, green and blue apart.
    ///
    /// # Panics
    ///
    /// Never: two units fit.
    fn pair(a: u8, b: u8) -> UnitColours {
        UnitColours::new(&[Rgb8::new(a, 20, 30), Rgb8::new(b, 40, 50)]).unwrap()
    }

    /// Checks the diff: the first frame is sent whole, an unchanged one sends nothing, a
    /// change sends only its unit, and an uncommitted frame is sent again.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_changed_units_are_sent() {
        let mut encoder = Encoder::new(Two);
        let first = encoder.encode(&pair(1, 2)).unwrap().unwrap();
        assert_eq!(first.packets(), &[(0, 1), (1, 2)]);
        first.commit();
        assert!(encoder.encode(&pair(1, 2)).unwrap().is_none());
        let change = encoder.encode(&pair(1, 7)).unwrap().unwrap();
        assert_eq!(change.packets(), &[(1, 7)]);
        drop(change);
        let again = encoder.encode(&pair(1, 7)).unwrap().unwrap();
        assert_eq!(again.packets(), &[(1, 7)]);
    }

    /// Checks that a restore forgets what was sent, so the next frame goes whole.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_restore_forgets_the_frame() {
        let mut encoder = Encoder::new(Two);
        encoder.encode(&pair(1, 2)).unwrap().unwrap().commit();
        assert_eq!(encoder.restore(), &[(9, 0)]);
        let whole = encoder.encode(&pair(1, 2)).unwrap().unwrap();
        assert_eq!(whole.packets(), &[(0, 1), (1, 2)]);
    }

    /// Checks that a frame of the wrong size is refused and that unit lists are capped.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn frames_hold_one_colour_per_unit() {
        let mut encoder = Encoder::new(Two);
        let one = UnitColours::new(&[Rgb8::new(1, 2, 3)]).unwrap();
        assert_eq!(
            encoder.encode(&one).err(),
            Some(FrameError::WrongUnits {
                expected: 2,
                got: 1
            })
        );
        assert_eq!(UnitColours::new(&[Rgb8::BLACK; MAX_UNITS + 1]), None);
        assert_eq!(UnitColours::all(Rgb8::BLACK, 99).colours().len(), MAX_UNITS);
    }
}
