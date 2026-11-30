//! Lian Li UNI HUB SL-Infinity (ENE 6K77 chip): fan count, sync mode, colours.
//!
//! Protocol reference: `docs/protocols/lianli-sl-infinity.md`. Every packet
//! starts with report id `0xE0`. Colour packets are output reports; whether
//! commands are output or feature reports is open question 1 in that file, so
//! command encoders return bytes and the caller picks the [`ReportKind`].
//!
//! [`ReportKind`]: aurion_core::ReportKind

use std::time::Duration;

use aurion_core::{
    HidId, HidReport, Hz, Pacing, ProductId, ReportId, ReportKind, Rgb8, Usage, UsagePage, VendorId,
};

use crate::{Driver, UnitColours};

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
/// The hub's control interface.
pub const HID: HidId = HidId {
    vendor: VENDOR,
    product: SL_INFINITY,
    usage_page: USAGE_PAGE,
    usage: USAGE,
};
/// The most frames a second Aurion sends, its own cautious choice.
///
/// The low end of the unmeasured 10 to 15 estimate (open question 3 in the protocol file). A
/// whole frame is 16 reports, 80 ms at [`MIN_REPORT_GAP`].
pub const MAX_FRAME_RATE: Hz = Hz::clamped(10);
/// How fast the hub takes writes.
pub const PACING: Pacing = Pacing {
    max_rate: MAX_FRAME_RATE,
    min_gap: MIN_REPORT_GAP,
};
/// The most LEDs the hub drives: every fan slot of every port.
pub const MAX_LEDS: usize = Port::ALL.len() * FANS_PER_PORT * (INNER_LEDS + OUTER_LEDS);
/// Bytes in the longest ring colour packet, the outer ring's: report id, channel, then each
/// fan slot's outer LEDs as three bytes.
const RING_REPORT_LEN: usize = 2 + FANS_PER_PORT * OUTER_LEDS * 3;
/// What every port shows when the hub is put back: lights off, as the static effect.
pub const RESTORE: Rgb8 = Rgb8::BLACK;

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

/// Encodes the colour packet for `ring` of `port` from `frame` as an output report.
///
/// It holds report id, channel command, then each fan's ring LEDs in R, B, G
/// byte order, brightness-limited, then zeros to the outer ring's length; the
/// transport pads it with zeros to the device's output report length, so an
/// inner ring's tail is the same on the wire either way.
#[must_use]
pub fn ring_colours(port: Port, ring: FanRing, frame: &PortFrame) -> HidReport {
    let mut bytes = [0; RING_REPORT_LEN];
    let leds = frame.fans.iter().flat_map(|fan| -> &[Rgb8] {
        match ring {
            FanRing::Inner => &fan.inner,
            FanRing::Outer => &fan.outer,
        }
    });
    let colours = leds.flat_map(|&led| {
        let c = limit_brightness(led);
        [c.r, c.b, c.g]
    });
    let head = [REPORT_ID.0, 0x30 + port.channel(ring)];
    for (slot, byte) in bytes.iter_mut().zip(head.into_iter().chain(colours)) {
        *slot = byte;
    }
    HidReport::from_array(ReportKind::Output, bytes)
}

/// Encodes the packet that hands the hub's lighting to software, sent once before the first
/// frame, as a feature report (open question 1 in the protocol file).
#[must_use]
pub const fn start() -> HidReport {
    HidReport::from_array(
        ReportKind::Feature,
        lighting_source(LightingSource::Software),
    )
}

/// Appends the four reports that show `colour` on every fan of `port` as a static effect.
///
/// Per ring, inner first: its colours as an output report, then the static apply as a
/// feature report, the order `aurion-probe lianli-static` proved on the owner's hub.
fn port_reports(port: Port, colour: Rgb8, out: &mut Vec<HidReport>) {
    let fan = FanColors {
        inner: [colour; INNER_LEDS],
        outer: [colour; OUTER_LEDS],
    };
    let frame = PortFrame {
        fans: [fan; FANS_PER_PORT],
    };
    for ring in FanRing::ALL {
        out.push(ring_colours(port, ring, &frame));
        out.push(HidReport::from_array(
            ReportKind::Feature,
            apply_static(port, ring),
        ));
    }
}

/// The SL-Infinity driven one static colour per port: every fan slot of a port shows its
/// port's colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hub;

impl Driver for Hub {
    type Packet = HidReport;
    const UNITS: usize = Port::ALL.len();
    const PACING: Pacing = PACING;

    fn encode(&self, sent: Option<&UnitColours>, frame: &UnitColours, out: &mut Vec<HidReport>) {
        for ((port, colour), unit) in Port::ALL.into_iter().zip(frame.colours()).zip(0..) {
            if sent.and_then(|sent| sent.colours().get(unit)) != Some(colour) {
                port_reports(port, *colour, out);
            }
        }
    }

    fn restore(&self, out: &mut Vec<HidReport>) {
        for port in Port::ALL {
            port_reports(port, RESTORE, out);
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

        let inner = ring_colours(port1, FanRing::Inner, &frame);
        let out = inner.bytes();
        assert_eq!(inner.kind(), ReportKind::Output);
        assert_eq!(out.len(), 146);
        assert_eq!(&out[..8], &[0xE0, 0x32, 0x11, 0x00, 0x00, 0x00, 0x00, 0x22]);
        assert_eq!(&out[95..98], &[0x00, 0x00, 0x22]);
        assert!(out[98..].iter().all(|&byte| byte == 0));

        let outer = ring_colours(port1, FanRing::Outer, &frame);
        assert_eq!(outer.bytes().len(), 2 + 4 * 12 * 3);
        assert_eq!(&outer.bytes()[..5], &[0xE0, 0x33, 0x00, 0x33, 0x00]);
    }

    /// Returns the four reports of the port whose inner channel is `channel`, every LED in the
    /// written-out bytes `rbg`: inner colours, inner apply, outer colours, outer apply.
    fn port_bytes(channel: u8, rbg: [u8; 3]) -> Vec<(ReportKind, Vec<u8>)> {
        let ring = |sub: u8, leds: usize| {
            let mut bytes = vec![0xE0, 0x30 + sub];
            bytes.extend(rbg.repeat(leds * 4));
            bytes.resize(146, 0);
            (ReportKind::Output, bytes)
        };
        let apply = |sub: u8| {
            let bytes = vec![0xE0, 0x10 + sub, 0x01, 0x02, 0x00, 0x00];
            (ReportKind::Feature, bytes)
        };
        vec![
            ring(channel, 8),
            apply(channel),
            ring(channel + 1, 12),
            apply(channel + 1),
        ]
    }

    /// Returns `reports` as kinds and bytes.
    fn shown(reports: &[HidReport]) -> Vec<(ReportKind, Vec<u8>)> {
        reports
            .iter()
            .map(|report| (report.kind(), report.bytes().to_vec()))
            .collect()
    }

    /// Checks the hub driver's frames, restore and start.
    ///
    /// A first frame lights every port, a later one only the port that changed, each colour
    /// in R, B, G order and capped at 460, and a restore turns every port off; the start
    /// packet hands lighting to software.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_hub_lights_each_port_once() {
        let colours = [
            Rgb8::new(0x10, 0x20, 0x30),
            Rgb8::new(0x40, 0x50, 0x60),
            Rgb8::new(0x70, 0x80, 0x90),
            Rgb8::new(255, 255, 255),
        ];
        let first = UnitColours::new(&colours).unwrap();
        let mut out = Vec::new();
        Hub.encode(None, &first, &mut out);
        let mut expected = port_bytes(0, [0x10, 0x30, 0x20]);
        expected.extend(port_bytes(2, [0x40, 0x60, 0x50]));
        expected.extend(port_bytes(4, [0x70, 0x90, 0x80]));
        expected.extend(port_bytes(6, [153, 153, 153]));
        assert_eq!(shown(&out), expected);

        let mut later = colours;
        later[2] = Rgb8::new(0x01, 0x02, 0x03);
        out.clear();
        Hub.encode(Some(&first), &UnitColours::new(&later).unwrap(), &mut out);
        assert_eq!(shown(&out), port_bytes(4, [0x01, 0x03, 0x02]));

        out.clear();
        Hub.restore(&mut out);
        let off: Vec<_> = [0, 2, 4, 6]
            .into_iter()
            .flat_map(|sub| port_bytes(sub, [0, 0, 0]))
            .collect();
        assert_eq!(shown(&out), off);
        assert_eq!(start().bytes(), &[0xE0, 0x10, 0x61, 0x00]);
        assert_eq!(start().kind(), ReportKind::Feature);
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
