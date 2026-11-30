//! How a device's LEDs are arranged: its id, how many fans and LEDs each part has, and the one
//! definition of the order its LEDs run in.

use crate::{Along, LedCount, LedIndex, ZoneSerial};

/// Identifies one device for as long as the service runs; unique within a device list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(u32);

impl DeviceId {
    /// Returns the id `id`; every number is a valid id.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns the id as a number, for keys and labels.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// A number of fans chained on one zone, at most [`FanCount::MAX`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanCount(u8);

impl FanCount {
    /// The most fans one zone can chain: more than any hub Aurion knows (the SL-Infinity
    /// chains four), low enough that a hostile count cannot balloon a buffer.
    pub const MAX: u8 = 16;

    /// Returns `fans` fans, or `None` when it is above [`Self::MAX`].
    #[must_use]
    pub const fn new(fans: u8) -> Option<Self> {
        if fans <= Self::MAX {
            Some(Self(fans))
        } else {
            None
        }
    }

    /// Returns `fans` fans, held at [`Self::MAX`]; for counts written in the source.
    #[must_use]
    pub const fn clamped(fans: u8) -> Self {
        if fans <= Self::MAX {
            Self(fans)
        } else {
            Self(Self::MAX)
        }
    }

    /// Returns the count as a `usize`.
    #[must_use]
    pub fn get(self) -> usize {
        usize::from(self.0)
    }
}

/// The index of one fan along its zone's chain, counted from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanIndex(pub u8);

/// Why a count was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CountError {
    /// A strip was given more LEDs than its header can drive.
    #[error("{} LEDs is more than the header's {}", count.value(), max.value())]
    TooManyLeds {
        /// The count asked for.
        count: LedCount,
        /// The most the header can drive.
        max: LedCount,
    },
}

/// How many LEDs a strip on a header has, which only the user can say, and the most the header
/// can drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StripLength {
    /// The LEDs on the strip, or `None` until the user enters them; never above `max`.
    count: Option<LedCount>,
    /// The most LEDs the header can drive.
    max: LedCount,
}

impl StripLength {
    /// Returns the length of a strip on a header that drives at most `max` LEDs, before the
    /// user has said how many it has.
    #[must_use]
    pub const fn unset(max: LedCount) -> Self {
        Self { count: None, max }
    }

    /// Returns this length with `count` LEDs.
    ///
    /// # Errors
    ///
    /// [`CountError::TooManyLeds`] when `count` is above the header's maximum.
    pub const fn with_count(self, count: LedCount) -> Result<Self, CountError> {
        if count.value() > self.max.value() {
            return Err(CountError::TooManyLeds {
                count,
                max: self.max,
            });
        }
        Ok(Self {
            count: Some(count),
            max: self.max,
        })
    }

    /// Returns how many LEDs the strip has, or `None` while the user has not said.
    #[must_use]
    pub const fn count(self) -> Option<LedCount> {
        self.count
    }

    /// Returns the most LEDs the header can drive.
    #[must_use]
    pub const fn max(self) -> LedCount {
        self.max
    }
}

/// Which ring or run of its zone an LED is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ring {
    /// A fan's inner ring.
    Inner,
    /// A fan's outer ring.
    Outer,
    /// A strip, or a single light.
    Run,
}

/// Where one LED of a zone sits in the zone's own terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    /// The fan it is on, for a zone of fans.
    pub fan: Option<FanIndex>,
    /// The ring or run it is on.
    pub ring: Ring,
    /// Its place along that ring or run.
    pub along: Along,
    /// Its index along the zone's whole chain, the order its colour is sent in.
    pub serial: ZoneSerial,
}

/// How a zone's LEDs sit in space, which decides how a preview draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Topology {
    /// Fans chained one after another, each with an inner and an outer ring.
    ///
    /// LEDs run fan by fan; within a fan the inner ring comes first, then the outer ring,
    /// each ring in its own clockwise order. [`Topology::places`] and
    /// [`Topology::fan_rings`] are the one place that order is written.
    Fans {
        /// Fans on the zone.
        fans: FanCount,
        /// LEDs on each fan's inner ring.
        inner: LedCount,
        /// LEDs on each fan's outer ring.
        outer: LedCount,
    },
    /// A straight run of LEDs on a header, first LED first.
    Strip(StripLength),
    /// One area the device lights as a whole, held as a single LED.
    Single,
}

impl Topology {
    /// Returns the strip's length when the topology is a strip, whose count the user enters;
    /// `None` for fans or a single light.
    #[must_use]
    pub const fn strip(self) -> Option<StripLength> {
        match self {
            Self::Strip(length) => Some(length),
            Self::Fans { .. } | Self::Single => None,
        }
    }

    /// Returns how many LEDs the topology has, or `None` for a strip whose length is not set.
    #[must_use]
    pub fn led_count(self) -> Option<usize> {
        match self {
            Self::Fans { fans, inner, outer } => Some(
                fans.get()
                    .saturating_mul(inner.get().saturating_add(outer.get())),
            ),
            Self::Strip(length) => length.count().map(LedCount::get),
            Self::Single => Some(1),
        }
    }

    /// Returns the place of LED `serial` of the zone, or `None` past its last LED.
    fn place(self, serial: usize) -> Option<Place> {
        let index = |value: usize| u16::try_from(value).ok().map(LedIndex);
        let run = |at: usize, count: LedCount| Along::new(index(at)?, count);
        let (fan, ring, along) = match self {
            Self::Fans { inner, outer, .. } => {
                let per_fan = inner.get().saturating_add(outer.get()).max(1);
                let (fan, within) = (serial / per_fan, serial % per_fan);
                let fan = Some(FanIndex(u8::try_from(fan).ok()?));
                match within.checked_sub(inner.get()) {
                    None => (fan, Ring::Inner, run(within, inner)?),
                    Some(on_outer) => (fan, Ring::Outer, run(on_outer, outer)?),
                }
            }
            Self::Strip(length) => (None, Ring::Run, run(serial, length.count()?)?),
            Self::Single => (None, Ring::Run, run(serial, LedCount::clamped(1))?),
        };
        Some(Place {
            fan,
            ring,
            along,
            serial: ZoneSerial(u16::try_from(serial).ok()?),
        })
    }

    /// Returns the place of each of the zone's LEDs, in the order their colours are held.
    pub fn places(self) -> impl Iterator<Item = Place> {
        let count = self.led_count().unwrap_or(0);
        (0..count).map_while(move |serial| self.place(serial))
    }

    /// Returns `leds`, one per LED in order, cut into each fan's (inner ring, outer ring); none
    /// for a strip or a single light.
    pub fn fan_rings<T>(self, leds: &[T]) -> impl Iterator<Item = (&[T], &[T])> {
        let split = match self {
            Self::Fans { inner, outer, .. } => {
                Some((inner.get(), inner.get().saturating_add(outer.get()).max(1)))
            }
            Self::Strip(_) | Self::Single => None,
        };
        let (inner, per_fan) = split.unwrap_or((0, usize::MAX));
        leds.chunks(per_fan)
            .filter(move |_| split.is_some())
            .map(move |fan| fan.split_at_checked(inner).unwrap_or((fan, &[])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns `count` LEDs.
    ///
    /// # Panics
    ///
    /// When `count` is above [`LedCount::MAX`].
    fn leds(count: u16) -> LedCount {
        LedCount::new(count).unwrap()
    }

    /// Returns a zone of `fans` fans with 2 inner and 3 outer LEDs each.
    ///
    /// # Panics
    ///
    /// When `fans` is above [`FanCount::MAX`].
    fn fans(fans: u8) -> Topology {
        Topology::Fans {
            fans: FanCount::new(fans).unwrap(),
            inner: leds(2),
            outer: leds(3),
        }
    }

    /// Checks that counts stop at their maximum: 16 fans, a header's maximum strip.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn counts_stop_at_their_maximum() {
        assert_eq!(FanCount::new(16).map(FanCount::get), Some(16));
        assert_eq!(FanCount::new(17), None);
        let unset = StripLength::unset(leds(1024));
        assert_eq!(
            unset.with_count(leds(1024)).map(StripLength::count),
            Ok(Some(leds(1024)))
        );
        assert_eq!(
            StripLength::unset(leds(20)).with_count(leds(21)),
            Err(CountError::TooManyLeds {
                count: leds(21),
                max: leds(20)
            })
        );
        assert_eq!(
            CountError::TooManyLeds {
                count: leds(21),
                max: leds(20)
            }
            .to_string(),
            "21 LEDs is more than the header's 20"
        );
    }

    /// Checks that a strip whose length is not set has no count and no places, and a single
    /// light has one.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn unset_strips_have_no_leds() {
        let unset = Topology::Strip(StripLength::unset(leds(1024)));
        assert_eq!(unset.led_count(), None);
        assert_eq!(unset.places().count(), 0);
        assert_eq!(Topology::Single.led_count(), Some(1));
        assert_eq!(fans(3).led_count(), Some(15));
        assert_eq!(unset.strip(), Some(StripLength::unset(leds(1024))));
        assert_eq!(fans(3).strip(), None);
        assert_eq!(Topology::Single.strip(), None);
    }

    /// Checks the fan order: fan by fan, the inner ring then the outer, each from its own 0,
    /// with the serial counting the whole chain.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn fans_run_inner_ring_then_outer() {
        let order: Vec<(Option<u8>, Ring, u16, u16)> = fans(2)
            .places()
            .map(|place| {
                (
                    place.fan.map(|fan| fan.0),
                    place.ring,
                    place.along.index().0,
                    place.serial.0,
                )
            })
            .collect();
        assert_eq!(
            order,
            vec![
                (Some(0), Ring::Inner, 0, 0),
                (Some(0), Ring::Inner, 1, 1),
                (Some(0), Ring::Outer, 0, 2),
                (Some(0), Ring::Outer, 1, 3),
                (Some(0), Ring::Outer, 2, 4),
                (Some(1), Ring::Inner, 0, 5),
                (Some(1), Ring::Inner, 1, 6),
                (Some(1), Ring::Outer, 0, 7),
                (Some(1), Ring::Outer, 1, 8),
                (Some(1), Ring::Outer, 2, 9),
            ]
        );
    }

    /// Checks that a zone's colours cut into the same rings the places name.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn colours_cut_into_the_same_rings() {
        let colours = [10, 11, 20, 21, 22, 30, 31, 40, 41, 42];
        let rings: Vec<(&[i32], &[i32])> = fans(2).fan_rings(&colours).collect();
        assert_eq!(
            rings,
            vec![
                (&[10, 11][..], &[20, 21, 22][..]),
                (&[30, 31][..], &[40, 41, 42][..])
            ]
        );
        assert_eq!(Topology::Single.fan_rings(&colours).count(), 0);
    }
}
