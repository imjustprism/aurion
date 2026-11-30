//! Lian Li UNI HUB SL-Infinity (ENE 6K77 chip): fan count, sync mode, colours.
//!
//! Protocol reference: `docs/protocols/lianli-sl-infinity.md`. Every packet
//! starts with report id `0xE0`. Colour packets are output reports; whether
//! commands are output or feature reports is open question 1 in that file, so
//! command encoders return bytes and the caller picks the [`ReportKind`].
//!
//! [`ReportKind`]: aurion_core::ReportKind

use std::time::Duration;

use aurion_core::{ProductId, ReportId, Rgb8, Usage, UsagePage, VendorId};

/// Lian Li's USB vendor id.
pub const VENDOR: VendorId = VendorId(0x0CF2);
/// The UNI HUB SL-Infinity's product id.
pub const SL_INFINITY: ProductId = ProductId(0xA102);
/// The vendor usage page of the hub's control interface (interface 1).
pub const USAGE_PAGE: UsagePage = UsagePage(0xFF72);
/// The usage of the hub's control interface within [`USAGE_PAGE`].
pub const USAGE: Usage = Usage(0xA1);
/// The report id every packet starts with.
pub const REPORT_ID: ReportId = ReportId(0xE0);
/// Fan ports on the hub.
pub const PORTS: u8 = 4;
/// Fans one port can chain, and the fans a colour packet always carries.
pub const FANS_PER_PORT: usize = 4;
/// LEDs on a fan's inner ring.
pub const INNER_LEDS: usize = 8;
/// LEDs on a fan's outer ring.
pub const OUTER_LEDS: usize = 12;
/// The most R + G + B one LED may draw: the manufacturer limit OpenRGB applies.
pub const LED_SUM_LIMIT: u16 = 460;
/// The shortest gap between two reports other drivers use without errors.
pub const MIN_REPORT_GAP: Duration = Duration::from_millis(5);

/// One of the hub's four fan ports, `0..4`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Port(u8);

impl Port {
    /// Every port, port 0 first; a test checks it holds [`PORTS`] distinct ports.
    pub const ALL: [Self; 4] = [Self(0), Self(1), Self(2), Self(3)];

    /// Returns the port with zero-based index `index`, or `None` when the hub has no such port.
    #[must_use]
    pub const fn new(index: u8) -> Option<Self> {
        if index < PORTS {
            Some(Self(index))
        } else {
            None
        }
    }

    /// Returns the zero-based index of the port.
    #[must_use]
    pub const fn index(self) -> u8 {
        self.0
    }

    /// Returns the sub-channel that addresses `ring` on this port.
    const fn channel(self, ring: FanRing) -> u8 {
        self.0 * 2
            + match ring {
                FanRing::Inner => 0,
                FanRing::Outer => 1,
            }
    }
}

/// How many fans are chained on one port, `1..=4`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PortFans(u8);

impl PortFans {
    /// Returns the count `count`, or `None` when it is not between 1 and [`FANS_PER_PORT`].
    #[must_use]
    pub fn new(count: u8) -> Option<Self> {
        (1..=FANS_PER_PORT)
            .contains(&usize::from(count))
            .then_some(Self(count))
    }
}

/// One of the two LED rings of an SL-Infinity fan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FanRing {
    /// The [`INNER_LEDS`] LEDs around the hub of the fan.
    Inner,
    /// The [`OUTER_LEDS`] LEDs around the frame of the fan.
    Outer,
}

impl FanRing {
    /// Both rings, inner first; a test checks it holds every variant once.
    pub const ALL: [Self; 2] = [Self::Inner, Self::Outer];
}

/// Who drives the hub's lighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LightingSource {
    /// The hub shows what software sends it.
    Software,
    /// The hub passes through the motherboard's ARGB header.
    Motherboard,
}

/// The colours of one fan, LED 0 first on each ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct FanColors {
    /// Inner ring colours.
    pub inner: [Rgb8; INNER_LEDS],
    /// Outer ring colours.
    pub outer: [Rgb8; OUTER_LEDS],
}

/// The colours of every fan slot on one port, fan 0 first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct PortFrame {
    /// One entry per fan slot; slots past the port's [`PortFans`] are ignored by the hub.
    pub fans: [FanColors; FANS_PER_PORT],
}

/// Returns `colour` scaled down so that R + G + B stays within [`LED_SUM_LIMIT`].
#[must_use]
pub fn limit_brightness(colour: Rgb8) -> Rgb8 {
    let sum = u16::from(colour.r) + u16::from(colour.g) + u16::from(colour.b);
    if sum <= LED_SUM_LIMIT {
        return colour;
    }
    let scale = |c: u8| {
        let scaled = u32::from(c) * u32::from(LED_SUM_LIMIT) / u32::from(sum);
        u8::try_from(scaled).unwrap_or(u8::MAX)
    };
    Rgb8::new(scale(colour.r), scale(colour.g), scale(colour.b))
}

/// Encodes the packet that tells the hub how many fans `port` has.
#[must_use]
pub const fn fan_count(port: Port, count: PortFans) -> [u8; 5] {
    [REPORT_ID.0, 0x10, 0x60, port.0 + 1, count.0]
}

/// Encodes the packet that hands lighting to software or to the motherboard header.
#[must_use]
pub const fn lighting_source(source: LightingSource) -> [u8; 4] {
    let flag = match source {
        LightingSource::Software => 0x00,
        LightingSource::Motherboard => 0x01,
    };
    [REPORT_ID.0, 0x10, 0x61, flag]
}

/// Encodes the packet that shows the last colours sent to `ring` of `port` as a static effect.
///
/// The bytes after the channel are mode static (`0x01`), speed `0x02`,
/// direction `0x00` and brightness `0x00` (full).
#[must_use]
pub const fn apply_static(port: Port, ring: FanRing) -> [u8; 6] {
    [
        REPORT_ID.0,
        0x10 + port.channel(ring),
        0x01,
        0x02,
        0x00,
        0x00,
    ]
}

/// Encodes the colour packet for `ring` of `port` from `frame` into `out`.
///
/// `out` is cleared first and holds report id, channel command, then each
/// fan's ring LEDs in R, B, G byte order, brightness-limited. The caller pads
/// it to the device's output report length.
pub fn ring_colours(port: Port, ring: FanRing, frame: &PortFrame, out: &mut Vec<u8>) {
    out.clear();
    out.extend_from_slice(&[REPORT_ID.0, 0x30 + port.channel(ring)]);
    for fan in &frame.fans {
        let leds: &[Rgb8] = match ring {
            FanRing::Inner => &fan.inner,
            FanRing::Outer => &fan.outer,
        };
        for &led in leds {
            let c = limit_brightness(led);
            out.extend_from_slice(&[c.r, c.b, c.g]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the port and ring lists hold every value once, in order.
    ///
    /// # Panics
    ///
    /// When a list misses, repeats or reorders a value.
    #[test]
    fn all_lists_are_complete_and_ordered() {
        let indices: Vec<u8> = Port::ALL.iter().map(|p| p.index()).collect();
        assert_eq!(indices, [0, 1, 2, 3]);
        assert_eq!(Port::ALL.len(), usize::from(PORTS));
        let position = |ring: FanRing| match ring {
            FanRing::Inner => 0,
            FanRing::Outer => 1,
        };
        let positions: Vec<usize> = FanRing::ALL.iter().map(|&r| position(r)).collect();
        assert_eq!(positions, [0, 1]);
    }

    const RED: Rgb8 = Rgb8::new(0x11, 0x00, 0x00);
    const GREEN: Rgb8 = Rgb8::new(0x00, 0x22, 0x00);
    const BLUE: Rgb8 = Rgb8::new(0x00, 0x00, 0x33);

    /// Checks that ports and fan counts reject out of range.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn ports_and_fan_counts_reject_out_of_range() {
        assert!(Port::new(3).is_some());
        assert!(Port::new(4).is_none());
        assert!(PortFans::new(0).is_none());
        assert!(PortFans::new(4).is_some());
        assert!(PortFans::new(5).is_none());
    }

    /// Checks that commands match the documented bytes.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn commands_match_the_documented_bytes() {
        let port3 = Port::new(3).unwrap();
        let three = PortFans::new(3).unwrap();
        assert_eq!(fan_count(port3, three), [0xE0, 0x10, 0x60, 0x04, 0x03]);
        assert_eq!(
            lighting_source(LightingSource::Software),
            [0xE0, 0x10, 0x61, 0x00]
        );
        assert_eq!(
            lighting_source(LightingSource::Motherboard),
            [0xE0, 0x10, 0x61, 0x01]
        );
        assert_eq!(
            apply_static(port3, FanRing::Inner),
            [0xE0, 0x16, 0x01, 0x02, 0x00, 0x00]
        );
        assert_eq!(
            apply_static(port3, FanRing::Outer),
            [0xE0, 0x17, 0x01, 0x02, 0x00, 0x00]
        );
    }

    /// Checks that ring colours use rbg order and the right ring.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn ring_colours_use_rbg_order_and_the_right_ring() {
        let mut frame = PortFrame::default();
        frame.fans[0].inner[0] = RED;
        frame.fans[0].inner[1] = GREEN;
        frame.fans[0].outer[0] = BLUE;
        frame.fans[3].inner[7] = GREEN;
        let port1 = Port::new(1).unwrap();
        let mut out = Vec::new();

        ring_colours(port1, FanRing::Inner, &frame, &mut out);
        assert_eq!(out.len(), 2 + 4 * 8 * 3);
        assert_eq!(&out[..8], &[0xE0, 0x32, 0x11, 0x00, 0x00, 0x00, 0x00, 0x22]);
        assert_eq!(&out[out.len() - 3..], &[0x00, 0x00, 0x22]);

        ring_colours(port1, FanRing::Outer, &frame, &mut out);
        assert_eq!(out.len(), 2 + 4 * 12 * 3);
        assert_eq!(&out[..5], &[0xE0, 0x33, 0x00, 0x33, 0x00]);
    }

    /// Checks that brightness is capped at the sum limit.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn brightness_is_capped_at_the_sum_limit() {
        assert_eq!(
            limit_brightness(Rgb8::new(200, 200, 60)),
            Rgb8::new(200, 200, 60)
        );
        assert_eq!(
            limit_brightness(Rgb8::new(255, 255, 255)),
            Rgb8::new(153, 153, 153)
        );
        assert_eq!(
            limit_brightness(Rgb8::new(255, 255, 0)),
            Rgb8::new(230, 230, 0)
        );
    }
}
