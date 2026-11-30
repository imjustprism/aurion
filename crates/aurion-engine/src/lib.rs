//! Aurion's effect engine: the colour of one LED as a pure function of the time it is given,
//! where the LED sits and the lighting's parameters.
//!
//! Nothing here reads a clock, sleeps or touches a device, and nothing allocates once a layout
//! is worked out. A caller works out each
//! LED's [`Spot`] with [`spot`] once per layout change and keeps it; each frame it reads the
//! time once, makes one [`Frame`] per lighting, which works out what every LED of that
//! lighting shares at that time, and asks the frame for each LED's colour.
//!
//! # Examples
//!
//! ```
//! use aurion_core::{
//!     Along, DeviceSerial, EffectKind, LedCount, LedIndex, LedPos, Lighting, Millis, Rgb8,
//! };
//! use aurion_engine::{Frame, spot};
//!
//! let led = LedPos {
//!     along: Along::new(LedIndex(0), LedCount::clamped(12)).unwrap(),
//!     serial: DeviceSerial(0),
//!     room: None,
//! };
//! let lighting = Lighting::of(EffectKind::Solid);
//! let at = spot(led, lighting.run, None);
//! let frame = Frame::new(&lighting, Millis(0));
//! assert_eq!(frame.colour(at), Rgb8::new(255, 122, 26));
//! ```

mod effects;
mod light;
pub mod render;

use aurion_core::{
    Along, Brightness, DeviceSerial, EffectParams, LedCount, LedIndex, LedPos, Lighting, Millis,
    Rgb8, RoomPoint, RunAcross,
};

pub use light::{dim, hue, mix};

/// A whole turn or run, in the steps of 1/65,536 a [`Turn`] counts.
const WHOLE: u32 = 65_536;

/// A share of a whole cycle or run, in steps of 1/65,536: 0 is the start, `u16::MAX` just short of
/// the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Turn(pub u16);

impl Turn {
    /// Returns `part` of `whole`, held below one; zero when `whole` is not above zero.
    fn share(part: i64, whole: i64) -> Self {
        if whole <= 0 {
            return Self(0);
        }
        let scaled = part.clamp(0, whole) * i64::from(u16::MAX) / whole;
        Self(u16::try_from(scaled).unwrap_or(u16::MAX))
    }

    /// Returns where LED `along` sits on its run: its index over the run's length.
    fn along(along: Along) -> Self {
        Self::of_index(along.index().0, along.count().value())
    }

    /// Returns where LED `along` sits on its run run backward: as the LED as far from the end
    /// sits forward.
    fn mirrored(along: Along) -> Self {
        let count = along.count().value();
        let last = count.saturating_sub(1);
        Self::of_index(last.saturating_sub(along.index().0), count)
    }

    /// Returns LED `index` of a run of `count` as a share: the index over the count.
    fn of_index(index: u16, count: u16) -> Self {
        let share = u32::from(index) * WHOLE / u32::from(count).max(1);
        Self(u16::try_from(share).unwrap_or(u16::MAX))
    }
}

/// Where an LED is, as an effect sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Spot {
    /// How far along the effect's run the LED sits: its ring or strip, or the layout's width.
    pub along: Turn,
    /// How far across the run it sits: the layout's height, or zero along a device.
    pub across: Turn,
    /// Where it sits along the run run backward: along a device, where the LED as far from
    /// the run's end sits forward, so a reversed effect is the forward one mirrored LED by
    /// LED; across the layout, `u16::MAX - along`.
    pub mirror: Turn,
    /// A number fixed for the LED and unrelated to its neighbours', for sparkles.
    pub seed: u32,
    /// What `along` and `across` measure: one ring or strip of a device, or the whole layout;
    /// a direction across the layout runs along a device as
    /// [`aurion_core::Direction::along_device`] says.
    pub run: RunAcross,
}

/// The box every LED of a layout sits in, which the whole-layout run is measured across.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RoomSpan {
    /// The top-left corner.
    min: RoomPoint,
    /// The bottom-right corner.
    max: RoomPoint,
}

impl RoomSpan {
    /// Returns the box around `points`, or `None` when there are none.
    pub fn of<I: IntoIterator<Item = RoomPoint>>(points: I) -> Option<Self> {
        points.into_iter().fold(None, |span, point| {
            let Some(Self { min, max }) = span else {
                return Some(Self {
                    min: point,
                    max: point,
                });
            };
            Some(Self {
                min: RoomPoint::new(min.x.min(point.x), min.y.min(point.y)),
                max: RoomPoint::new(max.x.max(point.x), max.y.max(point.y)),
            })
        })
    }

    /// Returns how far across and down the box `point` sits.
    fn place(self, point: RoomPoint) -> (Turn, Turn) {
        let part = |value: i32, low: i32, high: i32| {
            Turn::share(
                i64::from(value) - i64::from(low),
                i64::from(high) - i64::from(low),
            )
        };
        (
            part(point.x, self.min.x, self.max.x),
            part(point.y, self.min.y, self.max.y),
        )
    }
}

/// Returns LED `led` as an effect sees it under `run`.
///
/// Under [`RunAcross::EachDevice`] it sits along its own ring or strip; under
/// [`RunAcross::WholeLayout`] across `span`, the box of the whole layout. An LED with no place in the layout, or a layout with no
/// span, runs along its device.
#[must_use]
pub fn spot(led: LedPos, run: RunAcross, span: Option<RoomSpan>) -> Spot {
    let room = led.room.unwrap_or_default();
    let bits = u64::from(led.serial.0)
        ^ (u64::from(room.x.cast_unsigned()) << 16)
        ^ (u64::from(room.y.cast_unsigned()) << 40);
    let seed = u32::try_from(light::hash(bits) >> 32).unwrap_or(0);
    match (run, led.room, span) {
        (RunAcross::WholeLayout, Some(point), Some(span)) => {
            let (along, across) = span.place(point);
            Spot {
                along,
                across,
                mirror: Turn(u16::MAX - along.0),
                seed,
                run: RunAcross::WholeLayout,
            }
        }
        (RunAcross::EachDevice | RunAcross::WholeLayout, _, _) => Spot {
            along: Turn::along(led.along),
            across: Turn(0),
            mirror: Turn::mirrored(led.along),
            seed,
            run: RunAcross::EachDevice,
        },
    }
}

/// Returns the spot of each LED of one straight run of `count` LEDs with no place in the layout,
/// numbered from `first` along their device, as `run` sees them; for previews away from any
/// device.
pub fn run_spots(
    count: LedCount,
    first: DeviceSerial,
    run: RunAcross,
) -> impl Iterator<Item = Spot> {
    (0..count.value()).filter_map(move |index| {
        let along = Along::new(LedIndex(index), count)?;
        let led = LedPos {
            along,
            serial: DeviceSerial(first.0.saturating_add(index)),
            room: None,
        };
        Some(spot(led, run, None))
    })
}

/// One lighting at one time: what every LED it lights shares, worked out once a frame, so
/// each LED costs only what depends on where it sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Frame {
    /// The lighting's parameters.
    params: EffectParams,
    /// How bright its LEDs are.
    brightness: Brightness,
    /// What its effect shares across LEDs at this time.
    now: effects::Now,
}

impl Frame {
    /// Returns `lighting` at time `at`.
    #[must_use]
    pub fn new(lighting: &Lighting, at: Millis) -> Self {
        Self {
            params: lighting.params,
            brightness: lighting.brightness,
            now: effects::Now::of(lighting.effect, &lighting.params, at),
        }
    }

    /// Returns the colour of the LED at `spot`, at the lighting's brightness.
    #[must_use]
    pub fn colour(&self, spot: Spot) -> Rgb8 {
        dim(self.now.colour(&self.params, spot), self.brightness)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurion_core::{DeviceSerial, LedCount, LedIndex};

    /// Returns LED `index` of a 12-LED ring, LED `serial` of its device, at `room`.
    ///
    /// # Panics
    ///
    /// When `index` is not below 12.
    fn led(index: u16, serial: u16, room: Option<RoomPoint>) -> LedPos {
        LedPos {
            along: Along::new(LedIndex(index), LedCount::clamped(12)).unwrap(),
            serial: DeviceSerial(serial),
            room,
        }
    }

    /// Checks that along a device an LED sits by its index over its run, whatever the run
    /// setting when it has no place in the layout.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn along_a_device_leds_sit_by_index() {
        let quarter = spot(led(3, 3, None), RunAcross::EachDevice, None);
        assert_eq!((quarter.along, quarter.across), (Turn(16_384), Turn(0)));
        let unplaced = spot(led(6, 6, None), RunAcross::WholeLayout, None);
        assert_eq!(unplaced.along, Turn(32_768));
    }

    /// Checks that a reversed run is a mirror by LED index.
    ///
    /// On a 4-LED strip the LEDs sit at 0, a quarter, a half and three quarters forward, and
    /// at three quarters, a half, a quarter and 0 backward; across the layout backward is the
    /// far side of the box.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reverse_mirrors_by_led_index() {
        let four = |index: u16| {
            let led = LedPos {
                along: Along::new(LedIndex(index), LedCount::clamped(4)).unwrap(),
                serial: DeviceSerial(index),
                room: None,
            };
            let at = spot(led, RunAcross::EachDevice, None);
            (at.along, at.mirror)
        };
        let all: Vec<(Turn, Turn)> = (0..4).map(four).collect();
        assert_eq!(
            all,
            [
                (Turn(0), Turn(49_152)),
                (Turn(16_384), Turn(32_768)),
                (Turn(32_768), Turn(16_384)),
                (Turn(49_152), Turn(0)),
            ]
        );
        let span = RoomSpan::of([RoomPoint::new(0, 0), RoomPoint::new(100, 0)]);
        let across = spot(
            led(0, 0, Some(RoomPoint::new(25, 0))),
            RunAcross::WholeLayout,
            span,
        );
        assert_eq!((across.along, across.mirror), (Turn(16_383), Turn(49_152)));
    }

    /// Checks that across the layout an LED sits by its point in the layout's box, x along and
    /// y across, from 0 at the left and top to the last step at the right and bottom.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn across_the_layout_leds_sit_by_point() {
        let points = [
            RoomPoint::new(40, 100),
            RoomPoint::new(240, 20),
            RoomPoint::new(140, 60),
        ];
        let span = RoomSpan::of(points);
        let at = |point: RoomPoint| {
            let spot = spot(led(0, 0, Some(point)), RunAcross::WholeLayout, span);
            (spot.along, spot.across)
        };
        assert_eq!(at(points[0]), (Turn(0), Turn(u16::MAX)));
        assert_eq!(at(points[1]), (Turn(u16::MAX), Turn(0)));
        assert_eq!(at(points[2]), (Turn(32_767), Turn(32_767)));
        assert_eq!(RoomSpan::of([]), None);
    }

    /// Checks that LEDs at one index on two rings get different seeds, and one LED always the
    /// same.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn seeds_tell_leds_apart() {
        let first = spot(led(2, 2, None), RunAcross::EachDevice, None).seed;
        let second = spot(led(2, 22, None), RunAcross::EachDevice, None).seed;
        assert_ne!(first, second);
        assert_eq!(
            first,
            spot(led(2, 2, None), RunAcross::EachDevice, None).seed
        );
    }
}
