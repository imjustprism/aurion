//! Gigabyte RGB Fusion 2 USB controllers (ITE IT5711 family): device info, direct colours and static effects.
//!
//! Protocol reference: `docs/protocols/gigabyte-it5711.md`. Every packet is a
//! 64-byte feature report with report id `0xCC`.

use std::time::Duration;

use aurion_core::{
    HidId, HidReport, Hz, Pacing, ProductId, ReportId, ReportKind, Rgb8, Usage, UsagePage, VendorId,
};
use thiserror::Error;

use crate::{Driver, UnitColours};

/// ITE's USB vendor id.
pub const VENDOR: VendorId = VendorId(0x048D);
/// The IT5711 controller's product id.
pub const IT5711: ProductId = ProductId(0x5711);
/// The vendor usage page of the controller's interface.
pub const USAGE_PAGE: UsagePage = UsagePage(0xFF89);
/// The usage of the controller's interface within [`USAGE_PAGE`].
pub const USAGE: Usage = Usage(0xCC);
/// The report id every packet starts with.
pub const REPORT_ID: ReportId = ReportId(0xCC);
/// Bytes in every report, report id included.
pub const REPORT_LEN: usize = 64;
/// How long the controller needs after a built-in-effect switch (OpenRGB waits this long).
pub const EFFECT_SWITCH_SETTLE: Duration = Duration::from_millis(50);
/// Shortest time between two reports; no source documents a gap, so this is Aurion's cautious choice.
pub const MIN_REPORT_GAP: Duration = Duration::from_millis(2);
/// Bit in [`DeviceInfo::support_flags`] saying the firmware takes [`lamp_array_off`] (OpenRGB).
pub const SUPPORTS_LAMP_ARRAY: u8 = 0x02;
/// The most LEDs one ARGB header takes on `IT57xx` chips.
pub const MAX_HEADER_LEDS: usize = 256;
/// LEDs one direct-colour packet carries.
pub const LEDS_PER_PACKET: usize = 19;
/// The controller's interface.
pub const HID: HidId = HidId {
    vendor: VENDOR,
    product: IT5711,
    usage_page: USAGE_PAGE,
    usage: USAGE,
};
/// The most frames a second Aurion sends: its own cautious choice, as no source gives one and
/// none was measured. A frame is at most four reports, 8 ms at [`MIN_REPORT_GAP`].
pub const MAX_FRAME_RATE: Hz = Hz::clamped(10);
/// How fast the controller takes writes.
pub const PACING: Pacing = Pacing {
    max_rate: MAX_FRAME_RATE,
    min_gap: MIN_REPORT_GAP,
};
/// The ARGB headers of the owner's board (OpenRGB layout `it5711_10`), the ones the static
/// effect was confirmed on; Aurion lights each one colour.
pub const BOARD_HEADERS: [Header; 3] = [Header::Dled1, Header::Dled2, Header::Dled3];
/// The name the owner's controller gives in its info reply (`aurion-probe fusion-info`,
/// 2026-11-29): the one controller whose headers [`BOARD_HEADERS`] are known; any other is
/// not given headers.
pub const OWNER_CONTROLLER: &str = "IT5711-GIGABYTE V1.0.19.6";
/// What every header shows when the board is put back: lights off, as the static effect.
pub const RESTORE: Rgb8 = Rgb8::BLACK;

/// Offset of the 28-byte product name in the info reply.
const NAME_AT: usize = 12;
/// Length of the product name field in the info reply.
const NAME_LEN: usize = 28;

/// Encodes the request after which a feature read returns the [`DeviceInfo`] reply.
#[must_use]
pub const fn info_request() -> [u8; 3] {
    [REPORT_ID.0, 0x60, 0x00]
}

/// A 32-bit calibration word: which byte of a colour triple carries red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Calibration(pub u32);

/// Where red, green and blue go within each 3-byte LED triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ColourOrder {
    /// Byte index of red, 0 to 2.
    r: usize,
    /// Byte index of green, 0 to 2.
    g: usize,
    /// Byte index of blue, 0 to 2.
    b: usize,
}

impl ColourOrder {
    /// Returns the order a calibration word encodes, or `None` when it is not a permutation of 0, 1 and 2.
    #[must_use]
    pub fn from_calibration(word: Calibration) -> Option<Self> {
        let [_, r, g, b] = word.0.to_be_bytes();
        let (r, g, b) = (usize::from(r), usize::from(g), usize::from(b));
        let is_permutation = r < 3 && g < 3 && b < 3 && r != g && g != b && r != b;
        is_permutation.then_some(Self { r, g, b })
    }

    /// Returns `colour` as the three bytes the controller expects.
    fn encode(self, colour: Rgb8) -> [u8; 3] {
        let mut out = [0; 3];
        for (index, value) in [(self.r, colour.r), (self.g, colour.g), (self.b, colour.b)] {
            if let Some(slot) = out.get_mut(index) {
                *slot = value;
            }
        }
        out
    }
}

/// The controller's reply to [`info_request`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Product code byte.
    pub product: u8,
    /// Device number byte.
    pub device_num: u8,
    /// Whether the controller detects strip lengths itself (1) or not.
    pub strip_detect: u8,
    /// Firmware version word.
    pub firmware: u32,
    /// Packed LED-count nibbles for the ARGB headers, two headers per byte.
    pub argb_counts: [u8; 3],
    /// Bit flags of optional commands the firmware supports.
    pub support_flags: u8,
    /// Product name, up to its first NUL.
    pub name: String,
    /// Calibration words of strips 0 and 1, then the onboard RGB word.
    pub calibration: [Calibration; 3],
    /// Chip id word.
    pub chip_id: u32,
}

/// Why an info reply could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum InfoError {
    /// The reply is shorter than one report.
    #[error("info reply is {len} bytes, expected {REPORT_LEN}")]
    TooShort {
        /// Bytes received.
        len: usize,
    },
    /// The reply carries another report id.
    #[error("info reply has report id {got}, expected {REPORT_ID}")]
    WrongReportId {
        /// Report id received.
        got: ReportId,
    },
}

/// Returns the little-endian word at `at` in `buf`, or `None` past its end.
fn le_u32(buf: &[u8], at: usize) -> Option<u32> {
    let bytes = buf.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Returns the first report of `reply` once its length and report id check out.
///
/// # Errors
///
/// [`InfoError`] when the reply is short or carries another report id.
fn whole_report(reply: &[u8]) -> Result<&[u8; REPORT_LEN], InfoError> {
    let report: &[u8; REPORT_LEN] = reply
        .first_chunk()
        .ok_or(InfoError::TooShort { len: reply.len() })?;
    let [id, ..] = *report;
    if id == REPORT_ID.0 {
        Ok(report)
    } else {
        Err(InfoError::WrongReportId { got: ReportId(id) })
    }
}

/// Parses the info reply in `reply`, report id first.
///
/// # Errors
///
/// [`InfoError`] when the reply is short or carries another report id.
pub fn parse_info(reply: &[u8]) -> Result<DeviceInfo, InfoError> {
    let report = whole_report(reply)?;
    let [
        _,
        product,
        device_num,
        strip_detect,
        _,
        _,
        _,
        _,
        c8,
        c9,
        c10,
        flags,
        ..,
    ] = *report;
    let word = |at| le_u32(report, at).unwrap_or_default();
    let name_field = report.get(NAME_AT..NAME_AT + NAME_LEN).unwrap_or_default();
    let name = name_field.split(|&b| b == 0).next().unwrap_or_default();
    Ok(DeviceInfo {
        product,
        device_num,
        strip_detect,
        firmware: word(4),
        argb_counts: [c8, c9, c10],
        support_flags: flags,
        name: String::from_utf8_lossy(name).into_owned(),
        calibration: [
            Calibration(word(44)),
            Calibration(word(48)),
            Calibration(word(52)),
        ],
        chip_id: word(56),
    })
}

/// One of the board's addressable ARGB headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Header {
    /// `D_LED1`.
    Dled1,
    /// `D_LED2`.
    Dled2,
    /// `D_LED3`.
    Dled3,
    /// `D_LED4`.
    Dled4,
}

impl Header {
    /// Every header, `D_LED1` first; a test checks it holds every variant once.
    pub const ALL: [Self; 4] = [Self::Dled1, Self::Dled2, Self::Dled3, Self::Dled4];

    /// Returns the command byte that addresses this header's direct colours.
    const fn command(self) -> u8 {
        match self {
            Self::Dled1 => 0x58,
            Self::Dled2 => 0x59,
            Self::Dled3 => 0x62,
            Self::Dled4 => 0x63,
        }
    }

    /// Returns this header's bit in the built-in-effect-off mask.
    const fn effect_bit(self) -> u8 {
        match self {
            Self::Dled1 => 0x01,
            Self::Dled2 => 0x02,
            Self::Dled3 => 0x08,
            Self::Dled4 => 0x10,
        }
    }

    /// Returns the register that holds this header's built-in effect.
    const fn effect_register(self) -> EffectRegister {
        match self {
            Self::Dled1 => EffectRegister(0x25),
            Self::Dled2 => EffectRegister(0x26),
            Self::Dled3 => EffectRegister(0x27),
            Self::Dled4 => EffectRegister(0x90),
        }
    }

    /// Returns this header's bit in an effect packet's and the apply packet's zone mask.
    const fn effect_zone(self) -> ZoneMask {
        match self {
            Self::Dled1 => ZoneMask(0x0000_0020),
            Self::Dled2 => ZoneMask(0x0000_0040),
            Self::Dled3 => ZoneMask(0x0000_0080),
            Self::Dled4 => ZoneMask(0x0000_0100),
        }
    }

    /// Returns the name printed beside the header on the board, such as `D_LED1`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dled1 => "D_LED1",
            Self::Dled2 => "D_LED2",
            Self::Dled3 => "D_LED3",
            Self::Dled4 => "D_LED4",
        }
    }

    /// Returns the strip whose calibration word orders this header's colours.
    #[must_use]
    pub const fn strip(self) -> Strip {
        match self {
            Self::Dled1 => Strip(0),
            Self::Dled2 => Strip(1),
            Self::Dled3 => Strip(2),
            Self::Dled4 => Strip(3),
        }
    }
}

/// A calibration strip index: 0 and 1 come in the info reply, 2 to 5 in the calibration reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Strip(u8);

/// The calibration words of every strip, gathered from both replies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StripCalibration {
    /// Words for strips 0 to 5.
    words: [Calibration; 6],
}

impl StripCalibration {
    /// Returns the colour order of `strip`, or `None` when its word is unreadable.
    #[must_use]
    pub fn order(&self, strip: Strip) -> Option<ColourOrder> {
        let word = self.words.get(usize::from(strip.0))?;
        ColourOrder::from_calibration(*word)
    }
}

/// Encodes the request after which a feature read returns the calibration reply.
#[must_use]
pub const fn calibration_request() -> [u8; 3] {
    [REPORT_ID.0, 0x61, 0x00]
}

/// Combines the info reply's strip 0 and 1 words with the calibration reply in `reply`.
///
/// # Errors
///
/// [`InfoError`] when the reply is short or carries another report id.
pub fn parse_calibration(info: &DeviceInfo, reply: &[u8]) -> Result<StripCalibration, InfoError> {
    let report = whole_report(reply)?;
    let word = |at| Calibration(le_u32(report, at).unwrap_or_default());
    let [strip0, strip1, _] = info.calibration;
    Ok(StripCalibration {
        words: [strip0, strip1, word(4), word(8), word(12), word(16)],
    })
}

/// How many LEDs a header drives, rounded up to a bucket the controller knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LedBucket {
    /// Up to 32 LEDs.
    UpTo32,
    /// Up to 64 LEDs.
    UpTo64,
    /// Up to 256 LEDs, the most on `IT57xx` chips.
    UpTo256,
}

impl LedBucket {
    /// Returns the smallest bucket holding `leds`, or `None` above [`MAX_HEADER_LEDS`].
    #[must_use]
    pub const fn for_leds(leds: usize) -> Option<Self> {
        match leds {
            0..=32 => Some(Self::UpTo32),
            33..=64 => Some(Self::UpTo64),
            65..=MAX_HEADER_LEDS => Some(Self::UpTo256),
            _ => None,
        }
    }

    /// Returns the nibble the controller takes for this bucket.
    const fn nibble(self) -> u8 {
        match self {
            Self::UpTo32 => 0,
            Self::UpTo64 => 1,
            Self::UpTo256 => 2,
        }
    }
}

/// Encodes the packet that turns `LampArray` (Windows Dynamic Lighting) control off.
#[must_use]
pub const fn lamp_array_off() -> [u8; 3] {
    [REPORT_ID.0, 0x48, 0x00]
}

/// Encodes the packet that turns beat (hardware audio sync) mode off.
#[must_use]
pub const fn beat_off() -> [u8; 3] {
    [REPORT_ID.0, 0x31, 0x00]
}

/// Encodes the LED-count packet for `D_LED1` to `D_LED4`; onboard zones keep the 32 bucket.
#[must_use]
pub const fn led_counts(headers: [LedBucket; 4]) -> [u8; 5] {
    let [d1, d2, d3, d4] = headers;
    [
        REPORT_ID.0,
        0x34,
        (d2.nibble() << 4) | d1.nibble(),
        (d4.nibble() << 4) | d3.nibble(),
        0x00,
    ]
}

/// Encodes the packet that turns the built-in effect off on `headers` and on for the rest.
#[must_use]
pub fn builtin_effects_off(headers: &[Header]) -> [u8; 3] {
    let mask = headers.iter().fold(0, |mask, h| mask | h.effect_bit());
    [REPORT_ID.0, 0x32, mask]
}

/// Encodes the apply packet that ends a direct-colour update, with both zone masks zero.
#[must_use]
pub const fn apply_direct() -> [u8; 10] {
    [REPORT_ID.0, 0x28, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// A register that holds one effect zone's built-in effect: `0x20` to `0x27`, then `0x90` to `0x92`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EffectRegister(u8);

/// A set of effect zones, bit `n` for effect zone `n`, as effect and apply packets carry it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ZoneMask(u32);

impl ZoneMask {
    /// Returns the mask holding the effect zone of every header in `headers`.
    #[must_use]
    pub fn of(headers: &[Header]) -> Self {
        Self(headers.iter().fold(0, |mask, h| mask | h.effect_zone().0))
    }
}

/// A built-in effect's brightness, 0 (dark) to 255 (full).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Brightness(pub u8);

impl Brightness {
    /// Full brightness.
    pub const FULL: Self = Self(0xFF);
    /// No light, the lowest a breathing effect falls to.
    pub const OFF: Self = Self(0x00);
}

/// The effect type byte of a static colour (OpenRGB `EFFECT_STATIC`).
const EFFECT_STATIC: u8 = 0x01;

/// Bytes of an effect packet before its unused tail: header, both zone masks, type, brightness and colour 0.
const EFFECT_HEAD_LEN: usize = 18;

/// Encodes OpenRGB's controller reset in sending order: every effect register cleared, then apply-all.
///
/// The last report is the fast apply, `CC 28 FF 07`, which applies every zone
/// at once on the IT5711; nothing is saved to flash.
#[must_use]
pub const fn reset_reports() -> [[u8; 4]; 12] {
    /// Encodes the report that clears `register`.
    const fn clear(register: EffectRegister) -> [u8; 4] {
        [REPORT_ID.0, register.0, 0x00, 0x00]
    }
    [
        clear(EffectRegister(0x20)),
        clear(EffectRegister(0x21)),
        clear(EffectRegister(0x22)),
        clear(EffectRegister(0x23)),
        clear(EffectRegister(0x24)),
        clear(EffectRegister(0x25)),
        clear(EffectRegister(0x26)),
        clear(EffectRegister(0x27)),
        clear(EffectRegister(0x90)),
        clear(EffectRegister(0x91)),
        clear(EffectRegister(0x92)),
        [REPORT_ID.0, 0x28, 0xFF, 0x07],
    ]
}

/// Encodes a static built-in effect of `colour` at `brightness` for `header`.
///
/// Colour 0 is a little-endian `0x00RRGGBB` word, so its bytes are blue,
/// green, red, 0; every timing field is zero. The effect shows once
/// [`apply_effect`] names the header.
#[must_use]
pub fn static_effect(header: Header, colour: Rgb8, brightness: Brightness) -> [u8; REPORT_LEN] {
    let [z0, z1, z2, z3] = header.effect_zone().0.to_le_bytes();
    let head: [u8; EFFECT_HEAD_LEN] = [
        REPORT_ID.0,
        header.effect_register().0,
        z0,
        z1,
        z2,
        z3,
        0x00,
        0x00,
        0x00,
        0x00,
        0x00,
        EFFECT_STATIC,
        brightness.0,
        Brightness::OFF.0,
        colour.b,
        colour.g,
        colour.r,
        0x00,
    ];
    let mut report = [0; REPORT_LEN];
    if let Some(start) = report.first_chunk_mut() {
        *start = head;
    }
    report
}

/// Encodes the apply packet that shows the built-in effects just sent to `headers`.
#[must_use]
pub fn apply_effect(headers: &[Header]) -> [u8; 10] {
    let [z0, z1, z2, z3] = ZoneMask::of(headers).0.to_le_bytes();
    [REPORT_ID.0, 0x28, z0, z1, z2, z3, 0, 0, 0, 0]
}

/// Returns `bytes` as a feature report, the only kind the controller takes.
const fn feature<const N: usize>(bytes: [u8; N]) -> HidReport {
    HidReport::from_array(ReportKind::Feature, bytes)
}

/// Encodes the controller reset ([`reset_reports`]) as feature reports, sent before anything
/// else, as `aurion-probe fusion-reset` did before the static effect showed.
#[must_use]
pub fn reset() -> [HidReport; 12] {
    reset_reports().map(feature)
}

/// Encodes what goes after the info reply and before the first frame.
///
/// As `aurion-probe fusion-effect` sent it: `LampArray` off when `info` says the firmware
/// takes it, beat mode off, then built-in effects on for every zone. That last report carries
/// [`EFFECT_SWITCH_SETTLE`], which the transport waits out before the next report.
pub fn start(info: &DeviceInfo, out: &mut Vec<HidReport>) {
    if info.support_flags & SUPPORTS_LAMP_ARRAY != 0 {
        out.push(feature(lamp_array_off()));
    }
    out.push(feature(beat_off()));
    out.push(feature(builtin_effects_off(&[])).with_settle(EFFECT_SWITCH_SETTLE));
}

/// Appends the static effects of the headers that changed, then one apply naming them.
///
/// A header changed when its colour in `colours` differs from `sent`, or there is no `sent`.
/// When no header changed nothing is appended, not even an apply.
fn header_reports(sent: Option<&[Rgb8]>, colours: &[Rgb8], out: &mut Vec<HidReport>) {
    let mut changed = BOARD_HEADERS;
    let mut count = 0;
    for ((header, colour), unit) in BOARD_HEADERS.into_iter().zip(colours).zip(0..) {
        if sent.and_then(|sent| sent.get(unit)) == Some(colour) {
            continue;
        }
        out.push(feature(static_effect(header, *colour, Brightness::FULL)));
        if let Some(slot) = changed.get_mut(count) {
            *slot = header;
            count += 1;
        }
    }
    if let Some(headers) = changed.get(..count).filter(|headers| !headers.is_empty()) {
        out.push(feature(apply_effect(headers)));
    }
}

/// The owner's board driven one static built-in effect per ARGB header of [`BOARD_HEADERS`],
/// at full brightness; direct per-LED colours did not show on this board and are not used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Board;

impl Driver for Board {
    type Packet = HidReport;
    const UNITS: usize = BOARD_HEADERS.len();
    const PACING: Pacing = PACING;

    fn encode(&self, sent: Option<&UnitColours>, frame: &UnitColours, out: &mut Vec<HidReport>) {
        header_reports(sent.map(UnitColours::colours), frame.colours(), out);
    }

    fn restore(&self, out: &mut Vec<HidReport>) {
        header_reports(None, &[RESTORE; BOARD_HEADERS.len()], out);
    }
}

/// Why direct colours could not be encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum DirectError {
    /// More LEDs than one header takes.
    #[error("{count} LEDs on one header, the limit is {MAX_HEADER_LEDS}")]
    TooManyLeds {
        /// LEDs given.
        count: usize,
    },
}

/// Encodes `colours` for `header` as direct-colour reports into `out`, LED 0 first.
///
/// `out` is cleared first; each report is [`REPORT_LEN`] bytes holding up to
/// [`LEDS_PER_PACKET`] LEDs at their byte offset in the strip.
///
/// # Errors
///
/// [`DirectError::TooManyLeds`] when `colours` is longer than [`MAX_HEADER_LEDS`].
pub fn direct_colours(
    header: Header,
    colours: &[Rgb8],
    order: ColourOrder,
    out: &mut Vec<[u8; REPORT_LEN]>,
) -> Result<(), DirectError> {
    if colours.len() > MAX_HEADER_LEDS {
        return Err(DirectError::TooManyLeds {
            count: colours.len(),
        });
    }
    out.clear();
    for (chunk_index, chunk) in colours.chunks(LEDS_PER_PACKET).enumerate() {
        let offset = u16::try_from(chunk_index * LEDS_PER_PACKET * 3).map_err(|_| {
            DirectError::TooManyLeds {
                count: colours.len(),
            }
        })?;
        let count = u8::try_from(chunk.len() * 3).map_err(|_| DirectError::TooManyLeds {
            count: colours.len(),
        })?;
        let mut report = [0; REPORT_LEN];
        let [lo, hi] = offset.to_le_bytes();
        let body = [REPORT_ID.0, header.command(), lo, hi, count];
        let colour_bytes = chunk.iter().flat_map(|&c| order.encode(c));
        for (slot, byte) in report.iter_mut().zip(body.into_iter().chain(colour_bytes)) {
            *slot = byte;
        }
        out.push(report);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info_reply() -> [u8; REPORT_LEN] {
        let mut r = [0; REPORT_LEN];
        r[..12].copy_from_slice(&[
            0xCC, 0x01, 0x02, 0x01, 0x10, 0x20, 0x30, 0x40, 0xA1, 0xB2, 0xC3, 0x03,
        ]);
        r[12..18].copy_from_slice(b"IT5711");
        r[44..48].copy_from_slice(&[0x02, 0x01, 0x00, 0x00]);
        r[48..52].copy_from_slice(&[0x00, 0x01, 0x02, 0x00]);
        r[52..56].copy_from_slice(&[0x01, 0x02, 0x00, 0x00]);
        r[56..60].copy_from_slice(&[0x11, 0x57, 0x00, 0x00]);
        r
    }

    /// Checks that info reply fields land in their places.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn info_reply_fields_land_in_their_places() {
        let info = parse_info(&info_reply()).unwrap();
        assert_eq!(info.product, 0x01);
        assert_eq!(info.device_num, 0x02);
        assert_eq!(info.strip_detect, 0x01);
        assert_eq!(info.firmware, 0x4030_2010);
        assert_eq!(info.argb_counts, [0xA1, 0xB2, 0xC3]);
        assert_eq!(info.support_flags, 0x03);
        assert_eq!(info.name, "IT5711");
        assert_eq!(
            info.calibration,
            [
                Calibration(0x0000_0102),
                Calibration(0x0002_0100),
                Calibration(0x0000_0201)
            ]
        );
        assert_eq!(info.chip_id, 0x5711);
    }

    /// Checks that short and foreign replies are refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn short_and_foreign_replies_are_refused() {
        assert_eq!(
            parse_info(&info_reply()[..63]),
            Err(InfoError::TooShort { len: 63 })
        );
        let mut other = info_reply();
        other[0] = 0xE0;
        assert_eq!(
            parse_info(&other),
            Err(InfoError::WrongReportId {
                got: ReportId(0xE0)
            })
        );
    }

    /// Checks that calibration must be a permutation.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn calibration_must_be_a_permutation() {
        assert!(ColourOrder::from_calibration(Calibration(0x0000_0102)).is_some());
        assert!(ColourOrder::from_calibration(Calibration(0x0000_0000)).is_none());
        assert!(ColourOrder::from_calibration(Calibration(0x0000_0103)).is_none());
    }

    /// Checks that direct colours follow calibration and chunk by nineteen.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn direct_colours_follow_calibration_and_chunk_by_nineteen() {
        let grb = ColourOrder::from_calibration(Calibration(0x0001_0002)).unwrap();
        let colours = vec![Rgb8::new(0x11, 0x22, 0x33); 20];
        let mut out = Vec::new();
        direct_colours(Header::Dled3, &colours, grb, &mut out).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(
            &out[0][..8],
            &[0xCC, 0x62, 0x00, 0x00, 57, 0x22, 0x11, 0x33]
        );
        assert_eq!(&out[1][..8], &[0xCC, 0x62, 57, 0x00, 3, 0x22, 0x11, 0x33]);
        assert_eq!(out[1][8], 0);
    }

    /// Checks that too many leds are refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn too_many_leds_are_refused() {
        let rgb = ColourOrder::from_calibration(Calibration(0x0000_0102)).unwrap();
        let mut out = Vec::new();
        let colours = vec![Rgb8::BLACK; MAX_HEADER_LEDS + 1];
        assert_eq!(
            direct_colours(Header::Dled1, &colours, rgb, &mut out),
            Err(DirectError::TooManyLeds { count: 257 })
        );
    }

    /// Checks that the setup packets carry their documented bytes.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn setup_packets_carry_their_documented_bytes() {
        assert_eq!(calibration_request(), [0xCC, 0x61, 0x00]);
        assert_eq!(lamp_array_off(), [0xCC, 0x48, 0x00]);
        assert_eq!(beat_off(), [0xCC, 0x31, 0x00]);
        assert_eq!(
            led_counts([
                LedBucket::UpTo64,
                LedBucket::UpTo256,
                LedBucket::UpTo32,
                LedBucket::UpTo64
            ]),
            [0xCC, 0x34, 0x21, 0x10, 0x00]
        );
        assert_eq!(
            builtin_effects_off(&[Header::Dled1, Header::Dled3]),
            [0xCC, 0x32, 0x09]
        );
        assert_eq!(builtin_effects_off(&Header::ALL), [0xCC, 0x32, 0x1B]);
        assert_eq!(
            apply_direct(),
            [0xCC, 0x28, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
    }

    /// Checks that LED buckets switch at their documented boundaries.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn led_buckets_switch_at_their_boundaries() {
        assert_eq!(LedBucket::for_leds(32), Some(LedBucket::UpTo32));
        assert_eq!(LedBucket::for_leds(33), Some(LedBucket::UpTo64));
        assert_eq!(LedBucket::for_leds(64), Some(LedBucket::UpTo64));
        assert_eq!(LedBucket::for_leds(65), Some(LedBucket::UpTo256));
        assert_eq!(LedBucket::for_leds(256), Some(LedBucket::UpTo256));
        assert_eq!(LedBucket::for_leds(257), None);
    }

    /// Returns a calibration reply whose strip 2 to 5 words all differ.
    fn calibration_reply() -> [u8; REPORT_LEN] {
        let mut r = [0; REPORT_LEN];
        r[0] = 0xCC;
        r[4..8].copy_from_slice(&[0x00, 0x02, 0x01, 0x00]);
        r[8..12].copy_from_slice(&[0x01, 0x00, 0x02, 0x00]);
        r[12..16].copy_from_slice(&[0x02, 0x00, 0x01, 0x00]);
        r[16..20].copy_from_slice(&[0x01, 0x02, 0x00, 0x00]);
        r
    }

    /// Checks that each header takes its own strip's colour order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn each_header_takes_its_own_strips_order() {
        let info = parse_info(&info_reply()).unwrap();
        let strips = parse_calibration(&info, &calibration_reply()).unwrap();
        let colour = Rgb8::new(0xAA, 0xBB, 0xCC);
        let bytes = |strip: Strip| strips.order(strip).map(|o| o.encode(colour));
        assert_eq!(bytes(Header::Dled1.strip()), Some([0xAA, 0xBB, 0xCC]));
        assert_eq!(bytes(Header::Dled2.strip()), Some([0xCC, 0xBB, 0xAA]));
        assert_eq!(bytes(Header::Dled3.strip()), Some([0xCC, 0xAA, 0xBB]));
        assert_eq!(bytes(Header::Dled4.strip()), Some([0xBB, 0xCC, 0xAA]));
        assert_eq!(bytes(Strip(4)), Some([0xBB, 0xAA, 0xCC]));
        assert_eq!(bytes(Strip(5)), Some([0xAA, 0xCC, 0xBB]));
    }

    /// Checks that a short or foreign calibration reply is refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn short_and_foreign_calibration_replies_are_refused() {
        let info = parse_info(&info_reply()).unwrap();
        assert_eq!(
            parse_calibration(&info, &calibration_reply()[..20]),
            Err(InfoError::TooShort { len: 20 })
        );
        let mut other = calibration_reply();
        other[0] = 0x5A;
        assert_eq!(
            parse_calibration(&info, &other),
            Err(InfoError::WrongReportId {
                got: ReportId(0x5A)
            })
        );
    }

    /// Checks that the reset clears every effect register in order, then applies all zones.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reset_clears_every_effect_register_then_applies_all() {
        assert_eq!(
            reset_reports(),
            [
                [0xCC, 0x20, 0x00, 0x00],
                [0xCC, 0x21, 0x00, 0x00],
                [0xCC, 0x22, 0x00, 0x00],
                [0xCC, 0x23, 0x00, 0x00],
                [0xCC, 0x24, 0x00, 0x00],
                [0xCC, 0x25, 0x00, 0x00],
                [0xCC, 0x26, 0x00, 0x00],
                [0xCC, 0x27, 0x00, 0x00],
                [0xCC, 0x90, 0x00, 0x00],
                [0xCC, 0x91, 0x00, 0x00],
                [0xCC, 0x92, 0x00, 0x00],
                [0xCC, 0x28, 0xFF, 0x07],
            ]
        );
    }

    /// Checks that a static effect lands in each header's register and zone, colour as blue, green, red.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn static_effect_takes_each_headers_register_zone_and_bgr_colour() {
        let colour = Rgb8::new(0x11, 0x22, 0x33);
        let cases: [(Header, [u8; 18]); 4] = [
            (
                Header::Dled1,
                [
                    0xCC, 0x25, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xFF,
                    0x00, 0x33, 0x22, 0x11, 0x00,
                ],
            ),
            (
                Header::Dled2,
                [
                    0xCC, 0x26, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xFF,
                    0x00, 0x33, 0x22, 0x11, 0x00,
                ],
            ),
            (
                Header::Dled3,
                [
                    0xCC, 0x27, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xFF,
                    0x00, 0x33, 0x22, 0x11, 0x00,
                ],
            ),
            (
                Header::Dled4,
                [
                    0xCC, 0x90, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xFF,
                    0x00, 0x33, 0x22, 0x11, 0x00,
                ],
            ),
        ];
        for (header, head) in cases {
            let report = static_effect(header, colour, Brightness::FULL);
            assert_eq!(report[..18], head, "{header:?}");
            assert_eq!(report[18..], [0; 46], "{header:?}");
        }
    }

    /// Checks that a static effect carries the brightness it is given.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn static_effect_carries_its_brightness() {
        let report = static_effect(Header::Dled1, Rgb8::new(0xFF, 0xFF, 0xFF), Brightness(0x7F));
        assert_eq!(
            report[..18],
            [
                0xCC, 0x25, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x7F, 0x00,
                0xFF, 0xFF, 0xFF, 0x00,
            ]
        );
    }

    /// Checks that the effect apply packet carries the zone bits of the headers it names.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn apply_effect_carries_the_named_zones() {
        assert_eq!(
            apply_effect(&[Header::Dled1, Header::Dled2, Header::Dled3]),
            [0xCC, 0x28, 0xE0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
        assert_eq!(
            apply_effect(&[Header::Dled2, Header::Dled4]),
            [0xCC, 0x28, 0x40, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
        assert_eq!(
            apply_effect(&[]),
            [0xCC, 0x28, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
    }

    /// Checks that [`Header::ALL`] holds every variant once, in order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn header_all_holds_every_variant_once_in_order() {
        for (at, header) in Header::ALL.into_iter().enumerate() {
            let expected = match header {
                Header::Dled1 => 0,
                Header::Dled2 => 1,
                Header::Dled3 => 2,
                Header::Dled4 => 3,
            };
            assert_eq!(at, expected);
        }
    }

    /// Returns the 64-byte static effect report of `register` and `zone` in written-out
    /// `bgr` bytes at full brightness.
    fn effect_bytes(register: u8, zone: u8, bgr: [u8; 3]) -> Vec<u8> {
        let mut bytes = vec![
            0xCC, register, zone, 0, 0, 0, 0, 0, 0, 0, 0, 0x01, 0xFF, 0x00,
        ];
        bytes.extend(bgr);
        bytes.resize(REPORT_LEN, 0);
        bytes
    }

    /// Checks the board driver's frames and restore.
    ///
    /// A first frame sets each header's static effect in blue, green, red order then one apply
    /// naming all three, a later one only the header that changed, and a restore turns all
    /// three off; every report is a feature report.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_board_lights_each_header_once() {
        let colours = [
            Rgb8::new(0x11, 0x22, 0x33),
            Rgb8::new(0x44, 0x55, 0x66),
            Rgb8::new(0x77, 0x88, 0x99),
        ];
        let first = UnitColours::new(&colours).unwrap();
        let bytes = |out: &[HidReport]| -> Vec<Vec<u8>> {
            assert!(out.iter().all(|r| r.kind() == ReportKind::Feature));
            out.iter().map(|r| r.bytes().to_vec()).collect()
        };
        let mut out = Vec::new();
        Board.encode(None, &first, &mut out);
        assert_eq!(
            bytes(&out),
            vec![
                effect_bytes(0x25, 0x20, [0x33, 0x22, 0x11]),
                effect_bytes(0x26, 0x40, [0x66, 0x55, 0x44]),
                effect_bytes(0x27, 0x80, [0x99, 0x88, 0x77]),
                vec![0xCC, 0x28, 0xE0, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
        let mut later = colours;
        later[1] = Rgb8::new(0x01, 0x02, 0x03);
        out.clear();
        Board.encode(Some(&first), &UnitColours::new(&later).unwrap(), &mut out);
        assert_eq!(
            bytes(&out),
            vec![
                effect_bytes(0x26, 0x40, [0x03, 0x02, 0x01]),
                vec![0xCC, 0x28, 0x40, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
        out.clear();
        Board.encode(Some(&first), &first, &mut out);
        assert!(out.is_empty(), "an unchanged frame sends not even an apply");
        Board.restore(&mut out);
        assert_eq!(
            bytes(&out),
            vec![
                effect_bytes(0x25, 0x20, [0, 0, 0]),
                effect_bytes(0x26, 0x40, [0, 0, 0]),
                effect_bytes(0x27, 0x80, [0, 0, 0]),
                vec![0xCC, 0x28, 0xE0, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
    }

    /// Checks the start: the reset as feature reports, then `LampArray` off only when the
    /// firmware takes it, beat off and built-in effects on everywhere.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_start_follows_the_proven_path() {
        let resets = reset();
        assert_eq!(resets[0].bytes(), &[0xCC, 0x20, 0x00, 0x00]);
        assert_eq!(resets[11].bytes(), &[0xCC, 0x28, 0xFF, 0x07]);
        let mut info = parse_info(&info_reply()).unwrap();
        let mut out = Vec::new();
        start(&info, &mut out);
        let sent: Vec<&[u8]> = out.iter().map(HidReport::bytes).collect();
        assert_eq!(
            sent,
            [
                &[0xCC, 0x48, 0x00][..],
                &[0xCC, 0x31, 0x00],
                &[0xCC, 0x32, 0x00]
            ]
        );
        info.support_flags = 0x01;
        out.clear();
        start(&info, &mut out);
        assert_eq!(out.len(), 2);
    }
}
