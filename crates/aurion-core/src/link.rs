//! What a driver and a transport agree on: which HID interface a driver talks to, the reports it
//! encodes, and how fast and how far apart the transport lets them go.

use std::time::Duration;

use crate::{ProductId, ReportKind, Usage, UsagePage, VendorId};

/// A rate in whole events per second, at least 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hz(u16);

impl Hz {
    /// Returns the rate of `per_second` events a second, or `None` for 0.
    #[must_use]
    pub const fn new(per_second: u16) -> Option<Self> {
        if per_second == 0 {
            None
        } else {
            Some(Self(per_second))
        }
    }

    /// Returns the rate of `per_second` events a second, 0 held at 1; for rates written in the
    /// source.
    #[must_use]
    pub const fn clamped(per_second: u16) -> Self {
        if per_second == 0 {
            Self(1)
        } else {
            Self(per_second)
        }
    }

    /// Returns the events a second.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    /// Returns the time from one event to the next: a second over the rate.
    #[must_use]
    pub fn period(self) -> Duration {
        Duration::from_secs(1)
            .checked_div(u32::from(self.0))
            .unwrap_or(Duration::from_secs(1))
    }
}

/// How fast a device takes writes: the transport holds every frame and every packet to these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pacing {
    /// The most frames a second; a frame is every packet of one update.
    pub max_rate: Hz,
    /// The shortest time between any two packets.
    pub min_gap: Duration,
}

/// The four values that name the one HID interface (top-level collection) a driver talks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HidId {
    /// The USB vendor id.
    pub vendor: VendorId,
    /// The USB product id.
    pub product: ProductId,
    /// The collection's usage page.
    pub usage_page: UsagePage,
    /// The collection's usage within its page.
    pub usage: Usage,
}

/// One HID report as a driver encodes it, report id first, held without allocating; the
/// transport pads it to the device's report length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HidReport {
    /// Which report type carries it.
    kind: ReportKind,
    /// The bytes used, `1..=CAPACITY`.
    len: usize,
    /// The report's bytes, zero past `len`.
    bytes: [u8; Self::CAPACITY],
    /// How long the device needs after this report before it takes the next.
    settle: Duration,
}

impl HidReport {
    /// The longest report held: room for the longest a driver encodes, the SL-Infinity's
    /// outer-ring colours at 146 bytes; a test in `aurion-drivers` keeps every encoder under it.
    pub const CAPACITY: usize = 256;

    /// Returns `bytes` as a report of `kind`, or `None` when it is empty or longer than
    /// [`Self::CAPACITY`].
    #[must_use]
    pub fn new(kind: ReportKind, bytes: &[u8]) -> Option<Self> {
        let mut held = [0; Self::CAPACITY];
        held.get_mut(..bytes.len())?.copy_from_slice(bytes);
        (!bytes.is_empty()).then_some(Self {
            kind,
            len: bytes.len(),
            bytes: held,
            settle: Duration::ZERO,
        })
    }

    /// Returns `bytes` as a report of `kind`; an array longer than [`Self::CAPACITY`] or empty
    /// does not build.
    #[must_use]
    pub const fn from_array<const N: usize>(kind: ReportKind, bytes: [u8; N]) -> Self {
        const {
            assert!(
                N > 0 && N <= Self::CAPACITY,
                "a report holds 1 to CAPACITY bytes"
            );
        };
        let mut held = [0; Self::CAPACITY];
        if let Some(start) = held.first_chunk_mut::<N>() {
            *start = bytes;
        }
        Self {
            kind,
            len: N,
            bytes: held,
            settle: Duration::ZERO,
        }
    }

    /// Returns the report with the time the device needs after it before the next one; the
    /// transport waits it out.
    #[must_use]
    pub const fn with_settle(mut self, settle: Duration) -> Self {
        self.settle = settle;
        self
    }

    /// Returns how long the device needs after this report before it takes the next.
    #[must_use]
    pub const fn settle(&self) -> Duration {
        self.settle
    }

    /// Returns which report type carries it.
    #[must_use]
    pub const fn kind(&self) -> ReportKind {
        self.kind
    }

    /// Returns the report's bytes, report id first.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a rate is never 0 and a period is a second over it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn rates_are_never_zero() {
        assert_eq!(Hz::new(0), None);
        assert_eq!(
            Hz::new(10).map(Hz::period),
            Some(Duration::from_millis(100))
        );
        assert_eq!(Hz::new(1).map(Hz::get), Some(1));
    }

    /// Checks that a report keeps its bytes and refuses empty or oversized ones.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reports_keep_their_bytes() {
        let report = HidReport::new(ReportKind::Feature, &[0xE0, 0x10, 0x61]).unwrap();
        assert_eq!(report.bytes(), &[0xE0, 0x10, 0x61]);
        assert_eq!(report.kind(), ReportKind::Feature);
        assert_eq!(HidReport::new(ReportKind::Output, &[]), None);
        assert_eq!(HidReport::new(ReportKind::Output, &[0; 257]), None);
        assert!(HidReport::new(ReportKind::Output, &[1; 256]).is_some());
        let fixed = HidReport::from_array(ReportKind::Output, [0xCC, 0x28]);
        assert_eq!(
            (fixed.kind(), fixed.bytes()),
            (ReportKind::Output, &[0xCC, 0x28][..])
        );
    }
}
