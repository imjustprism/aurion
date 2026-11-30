//! Where an LED is and when a frame is: counts and indices of LEDs, an LED's place along its run
//! and in the room, and the time an effect is evaluated at.

/// A time in whole milliseconds since a clock started; read once per frame and passed down, so
/// an effect is a pure function of the value it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Millis(pub u64);

/// A number of LEDs on one ring, strip or header, at most [`LedCount::MAX`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedCount(u16);

impl LedCount {
    /// The most LEDs one ring or header holds: the IT5711's top LED-count bucket
    /// (`docs/protocols/gigabyte-it5711.md`), above any fan ring.
    pub const MAX: u16 = 1024;

    /// Returns `count` LEDs, or `None` when it is above [`Self::MAX`].
    #[must_use]
    pub const fn new(count: u16) -> Option<Self> {
        if count <= Self::MAX {
            Some(Self(count))
        } else {
            None
        }
    }

    /// Returns `count` LEDs, held at [`Self::MAX`]; for counts written in the source.
    #[must_use]
    pub const fn clamped(count: u16) -> Self {
        if count <= Self::MAX {
            Self(count)
        } else {
            Self(Self::MAX)
        }
    }

    /// Returns the count as written, `0..=MAX`.
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }

    /// Returns the count as a `usize`, for sizing buffers.
    #[must_use]
    pub fn get(self) -> usize {
        usize::from(self.0)
    }
}

/// One LED's index along its own run, a fan ring or a strip, counted from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedIndex(pub u16);

/// One LED's index along its zone's whole chain, the order its colour is sent in, counted
/// from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ZoneSerial(pub u16);

impl ZoneSerial {
    /// Returns this LED's index along its device's whole chain, for a zone whose first LED
    /// is `first` of the device; held at the last index.
    #[must_use]
    pub const fn on_device(self, first: DeviceSerial) -> DeviceSerial {
        DeviceSerial(first.0.saturating_add(self.0))
    }
}

/// One LED's index along its device's whole chain, over every zone, counted from 0; it keeps
/// LEDs on different rings apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DeviceSerial(pub u16);

impl DeviceSerial {
    /// Returns the index `count` LEDs further on, held at the last index; for the first LED of
    /// the next zone.
    #[must_use]
    pub fn after(self, count: usize) -> Self {
        Self(
            self.0
                .saturating_add(u16::try_from(count).unwrap_or(u16::MAX)),
        )
    }
}

/// Where an LED sits along its run (a fan ring or a strip): its index and the run's length.
///
/// The index is always below the count, so a run of no LEDs has no places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Along {
    /// The LED's index along the run; below `count`.
    index: LedIndex,
    /// The LEDs on the run.
    count: LedCount,
}

impl Along {
    /// Returns LED `index` of a run of `count`, or `None` when the index is not on the run.
    #[must_use]
    pub const fn new(index: LedIndex, count: LedCount) -> Option<Self> {
        if index.0 < count.0 {
            Some(Self { index, count })
        } else {
            None
        }
    }

    /// Returns the LED's index along the run.
    #[must_use]
    pub const fn index(self) -> LedIndex {
        self.index
    }

    /// Returns the LEDs on the run.
    #[must_use]
    pub const fn count(self) -> LedCount {
        self.count
    }
}

/// A point in the layout space, in layout units: one unit is one pixel of the Layout page's
/// canvas at 100% scale, x growing to the right and y downward.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct RoomPoint {
    /// Units from the canvas's left edge.
    pub x: i32,
    /// Units from the canvas's top edge.
    pub y: i32,
}

impl RoomPoint {
    /// Returns the point `x` units across and `y` down.
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Everything an effect may know about where an LED is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LedPos {
    /// Its place along its own ring or strip.
    pub along: Along,
    /// Its index along its device's whole chain, which keeps LEDs on different rings apart.
    pub serial: DeviceSerial,
    /// Where it sits in the layout, when the device has a place there.
    pub room: Option<RoomPoint>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a place along a run needs an index below the run's length.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn along_needs_an_index_on_the_run() {
        let twelve = LedCount::new(12).unwrap();
        let last = Along::new(LedIndex(11), twelve).unwrap();
        assert_eq!((last.index(), last.count()), (LedIndex(11), twelve));
        assert_eq!(Along::new(LedIndex(12), twelve), None);
        assert_eq!(Along::new(LedIndex(0), LedCount::clamped(0)), None);
        assert_eq!(LedCount::new(1025), None);
        assert_eq!(LedCount::clamped(4000).value(), 1024);
    }

    /// Checks device indices: a zone's LED 3 on a device whose zone starts at LED 60 is the
    /// device's LED 63, the next zone after 40 LEDs starts at 100, and both hold at the end.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn zone_indices_become_device_indices() {
        let first = DeviceSerial(60);
        assert_eq!(ZoneSerial(3).on_device(first), DeviceSerial(63));
        assert_eq!(first.after(40), DeviceSerial(100));
        assert_eq!(first.after(usize::MAX), DeviceSerial(u16::MAX));
        assert_eq!(
            ZoneSerial(9).on_device(DeviceSerial(u16::MAX)),
            DeviceSerial(u16::MAX)
        );
    }
}
