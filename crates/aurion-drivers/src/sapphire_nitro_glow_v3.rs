//! Sapphire Nitro Glow V3: the lighting controller on Sapphire NITRO+ Radeon cards, on the GPU's I2C bus.
//!
//! Protocol reference: `docs/protocols/sapphire-nitro-glow-v3.md`. The
//! controller is one byte-wide register file at one 7-bit address, read with
//! SMBus read-byte-data and written with write-byte-data transfers. Facts come
//! from OpenRGB (GPL-2.0-or-later, facts only) and the owner's machine; that
//! file names each line. Only the external control, mode and colour registers
//! are ever written; brightness (`0x3E`) is read only, as no source gives its
//! range.

use std::time::Duration;

use aurion_core::{
    Hz, I2cAddress, I2cRegister, Pacing, PciDeviceId, PciIds, PciSubsystemDeviceId,
    PciSubsystemVendorId, PciVendorId, Rgb8, SmbusByteRead, SmbusByteWrite,
};
use thiserror::Error;

use crate::{Driver, UnitColours};

/// The Sapphire NITRO+ RX 9070 XT: AMD Navi 48 (`1002:7550`) on Sapphire board `1DA2:E489`.
///
/// Source: the owner's Device Manager, and OpenRGB `pci_ids.h` (`AMD_NAVI48_DEV`, `SAPPHIRE_NAVI48_NITRO_PLUS_SUB_DEV`).
pub const NITRO_PLUS_RX_9070_XT: PciIds = PciIds {
    vendor: PciVendorId(0x1002),
    device: PciDeviceId(0x7550),
    subsystem_vendor: PciSubsystemVendorId(0x1DA2),
    subsystem_device: PciSubsystemDeviceId(0xE489),
};

/// Every card this driver talks to; nothing is sent to a card whose four ids are not here.
pub const ID_TABLE: [PciIds; 1] = [NITRO_PLUS_RX_9070_XT];

/// The controller's 7-bit address on the GPU's OEM I2C line (OpenRGB `SAPPHIRE_NITRO_GLOW_V3_ADDR`).
pub const ADDRESS: I2cAddress = I2cAddress(0x28);

/// The shortest gap between two transfers: Aurion's own conservative choice, as no source gives one.
pub const MIN_TRANSFER_GAP: Duration = Duration::from_millis(5);

/// A register of the controller that Aurion reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Register {
    /// External control flag, `0x0F`.
    ExternalControl,
    /// Lighting mode, `0x10`.
    Mode,
    /// Red intensity, `0x1A`.
    Red,
    /// Green intensity, `0x1B`.
    Green,
    /// Blue intensity, `0x1C`.
    Blue,
    /// Brightness, `0x3E`; its scale is unknown.
    Brightness,
}

impl Register {
    /// The registers that make up [`NitroState`], in the order [`parse_state`] takes their bytes.
    pub const STATE: [Self; 6] = [
        Self::Mode,
        Self::ExternalControl,
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::Brightness,
    ];

    /// Returns the register's number (OpenRGB `SapphireNitroGlowV3Controller.h`).
    #[must_use]
    pub const fn offset(self) -> I2cRegister {
        I2cRegister(match self {
            Self::ExternalControl => 0x0F,
            Self::Mode => 0x10,
            Self::Red => 0x1A,
            Self::Green => 0x1B,
            Self::Blue => 0x1C,
            Self::Brightness => 0x3E,
        })
    }
}

/// A lighting mode as the mode register holds it (OpenRGB `SapphireNitroGlowV3Controller.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Rainbow wave, `0x00`.
    Rainbow,
    /// Runway, `0x01`.
    Runway,
    /// Colour cycle, `0x02`.
    ColourCycle,
    /// Serial, `0x03`.
    Serial,
    /// Sapphire blue, `0x04`.
    SapphireBlue,
    /// Audio visualisation, `0x05`.
    AudioVisualisation,
    /// One colour from the colour registers, `0x06` (OpenRGB's "Static").
    Custom,
    /// Lights off, `0x07`.
    Off,
    /// External control, `0xFF`; read back only.
    External,
}

impl Mode {
    /// Every mode; a test checks it holds each variant once.
    pub const ALL: [Self; 9] = [
        Self::Rainbow,
        Self::Runway,
        Self::ColourCycle,
        Self::Serial,
        Self::SapphireBlue,
        Self::AudioVisualisation,
        Self::Custom,
        Self::Off,
        Self::External,
    ];

    /// Returns the byte the mode register holds for this mode.
    #[must_use]
    pub const fn byte(self) -> u8 {
        match self {
            Self::Rainbow => 0x00,
            Self::Runway => 0x01,
            Self::ColourCycle => 0x02,
            Self::Serial => 0x03,
            Self::SapphireBlue => 0x04,
            Self::AudioVisualisation => 0x05,
            Self::Custom => 0x06,
            Self::Off => 0x07,
            Self::External => 0xFF,
        }
    }

    /// Returns the mode whose register byte is `byte`, or `None` when no source names it.
    #[must_use]
    pub fn from_byte(byte: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.byte() == byte)
    }
}

/// Whether the external control register is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExternalControl {
    /// `0x00`.
    Off,
    /// `0x01`.
    On,
}

/// The brightness register's raw byte; its range and scale are not documented, so it is only shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RawBrightness(pub u8);

/// The controller's lighting state as read from [`Register::STATE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NitroState {
    /// The mode register.
    pub mode: Mode,
    /// The external control register.
    pub external: ExternalControl,
    /// The colour registers, red from `0x1A`, green from `0x1B`, blue from `0x1C`.
    pub colour: Rgb8,
    /// The brightness register.
    pub brightness: RawBrightness,
}

/// Why the bytes read from the controller do not form a [`NitroState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum StateError {
    /// Not one byte per register of [`Register::STATE`].
    #[error("expected {expected} register bytes, got {got}")]
    WrongLength {
        /// Bytes a state needs.
        expected: usize,
        /// Bytes given.
        got: usize,
    },
    /// The mode register holds a value no source names.
    #[error("mode register holds {byte:#04x}, which no source names")]
    UnknownMode {
        /// The byte read.
        byte: u8,
    },
    /// The external control register holds something other than 0 or 1.
    #[error("external control register holds {byte:#04x}, expected 0x00 or 0x01")]
    BadExternalControl {
        /// The byte read.
        byte: u8,
    },
}

/// Returns the transfer that reads `register` of the controller at [`ADDRESS`].
#[must_use]
pub const fn read_request(register: Register) -> SmbusByteRead {
    SmbusByteRead {
        address: ADDRESS,
        register: register.offset(),
    }
}

/// Parses the bytes read from [`Register::STATE`], one per register in that order.
///
/// # Errors
///
/// [`StateError::WrongLength`] when `raw` is not one byte per register,
/// [`StateError::UnknownMode`] or [`StateError::BadExternalControl`] when a
/// register holds a value no source names.
pub fn parse_state(raw: &[u8]) -> Result<NitroState, StateError> {
    let &[mode, external, r, g, b, brightness] = raw else {
        return Err(StateError::WrongLength {
            expected: Register::STATE.len(),
            got: raw.len(),
        });
    };
    let mode = Mode::from_byte(mode).ok_or(StateError::UnknownMode { byte: mode })?;
    let external = match external {
        0x00 => ExternalControl::Off,
        0x01 => ExternalControl::On,
        byte => return Err(StateError::BadExternalControl { byte }),
    };
    Ok(NitroState {
        mode,
        external,
        colour: Rgb8::new(r, g, b),
        brightness: RawBrightness(brightness),
    })
}

/// A lighting effect the card runs on its own, which [`release`] hands the card back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HardwareEffect {
    /// [`Mode::Rainbow`].
    Rainbow,
    /// [`Mode::Runway`].
    Runway,
    /// [`Mode::ColourCycle`].
    ColourCycle,
    /// [`Mode::Serial`].
    Serial,
    /// [`Mode::SapphireBlue`].
    SapphireBlue,
    /// [`Mode::Off`].
    Off,
}

impl HardwareEffect {
    /// Every effect; a test checks it holds each variant once.
    pub const ALL: [Self; 6] = [
        Self::Rainbow,
        Self::Runway,
        Self::ColourCycle,
        Self::Serial,
        Self::SapphireBlue,
        Self::Off,
    ];

    /// Returns the mode register value for this effect.
    #[must_use]
    pub const fn mode(self) -> Mode {
        match self {
            Self::Rainbow => Mode::Rainbow,
            Self::Runway => Mode::Runway,
            Self::ColourCycle => Mode::ColourCycle,
            Self::Serial => Mode::Serial,
            Self::SapphireBlue => Mode::SapphireBlue,
            Self::Off => Mode::Off,
        }
    }

    /// Returns the effect's name on the command line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rainbow => "rainbow",
            Self::Runway => "runway",
            Self::ColourCycle => "colour-cycle",
            Self::Serial => "serial",
            Self::SapphireBlue => "sapphire-blue",
            Self::Off => "off",
        }
    }
}

/// Returns the transfer that writes `value` into `register` of the controller at [`ADDRESS`].
const fn write_request(register: Register, value: u8) -> SmbusByteWrite {
    SmbusByteWrite {
        address: ADDRESS,
        register: register.offset(),
        value,
    }
}

/// Returns the external control write for `flag`.
const fn external_write(flag: ExternalControl) -> SmbusByteWrite {
    write_request(
        Register::ExternalControl,
        match flag {
            ExternalControl::Off => 0x00,
            ExternalControl::On => 0x01,
        },
    )
}

/// Returns the mode write for `mode`, or `None` for [`Mode::External`], which no source writes.
const fn mode_write(mode: Mode) -> Option<SmbusByteWrite> {
    match mode {
        Mode::External => None,
        Mode::Rainbow
        | Mode::Runway
        | Mode::ColourCycle
        | Mode::Serial
        | Mode::SapphireBlue
        | Mode::AudioVisualisation
        | Mode::Custom
        | Mode::Off => Some(write_request(Register::Mode, mode.byte())),
    }
}

/// Returns the colour writes for `colour`: red, green, blue.
const fn colour_writes(colour: Rgb8) -> [SmbusByteWrite; 3] {
    [
        write_request(Register::Red, colour.r),
        write_request(Register::Green, colour.g),
        write_request(Register::Blue, colour.b),
    ]
}

/// Encodes a static colour: external control off, mode custom, then red, green, blue.
///
/// The order is OpenRGB's "Static" mode followed by its colour update
/// (`RGBController_SapphireNitroGlowV3.cpp`, `DeviceUpdateMode` and `DeviceUpdateLEDs`).
#[must_use]
pub const fn static_colour(colour: Rgb8) -> [SmbusByteWrite; 5] {
    let [red, green, blue] = colour_writes(colour);
    [
        external_write(ExternalControl::Off),
        write_request(Register::Mode, Mode::Custom.byte()),
        red,
        green,
        blue,
    ]
}

/// Encodes handing the card back to `effect`: external control off, then the effect's mode.
///
/// OpenRGB switches every hardware effect this way; for "off" it also zeroes
/// the colour first, which this does not, as the mode alone selects the effect.
#[must_use]
pub const fn release(effect: HardwareEffect) -> [SmbusByteWrite; 2] {
    [
        external_write(ExternalControl::Off),
        write_request(Register::Mode, effect.mode().byte()),
    ]
}

/// The most frames a second Aurion sends: its own cautious choice, as no source gives one and
/// none was measured. A first frame is five transfers, 25 ms at [`MIN_TRANSFER_GAP`].
pub const MAX_FRAME_RATE: Hz = Hz::clamped(10);
/// How fast the card takes writes.
pub const PACING: Pacing = Pacing {
    max_rate: MAX_FRAME_RATE,
    min_gap: MIN_TRANSFER_GAP,
};

/// What the card's LEDs make of each channel: the share of a full channel that looks as
/// bright as full blue, out of 255.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WhiteBalance {
    /// Red's share, out of 255.
    pub red: u8,
    /// Green's share, out of 255.
    pub green: u8,
    /// Blue's share, out of 255.
    pub blue: u8,
}

/// Provisional white balance of the owner's card, from one point.
///
/// Source: the owner's eye test 2026-11-30, one point, provisional: `FF FF FF` looked yellow
/// and `0F 19 FF` (15, 25, 255) looked white. Not calibrated: the card's response is not linear (150, 190, 255 and 70, 110, 255 still
/// looked yellowish), and this scales each channel by one straight gain.
pub const WHITE_BALANCE: WhiteBalance = WhiteBalance {
    red: 15,
    green: 25,
    blue: 255,
};

impl WhiteBalance {
    /// Returns `colour` with each channel scaled by its share, rounded to the nearest step.
    #[must_use]
    pub fn apply(self, colour: Rgb8) -> Rgb8 {
        let scale = |channel: u8, share: u8| {
            let scaled = (u16::from(channel) * u16::from(share) + 127) / 255;
            u8::try_from(scaled).unwrap_or(u8::MAX)
        };
        Rgb8::new(
            scale(colour.r, self.red),
            scale(colour.g, self.green),
            scale(colour.b, self.blue),
        )
    }
}

/// The card driven one colour for the whole card through custom mode, white-balanced, and put
/// back in the state read before the first write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    /// The state read before Aurion wrote anything, which [`Driver::restore`] puts back.
    before: NitroState,
}

impl Card {
    /// Returns the driver for a card that was in state `before` when Aurion found it.
    #[must_use]
    pub const fn new(before: NitroState) -> Self {
        Self { before }
    }
}

impl Driver for Card {
    type Packet = SmbusByteWrite;
    const UNITS: usize = 1;
    const PACING: Pacing = PACING;

    /// Sends [`static_colour`] for the first frame, then only the three colour writes, as
    /// OpenRGB's colour update does once the mode is set.
    fn encode(
        &self,
        sent: Option<&UnitColours>,
        frame: &UnitColours,
        out: &mut Vec<SmbusByteWrite>,
    ) {
        let Some(colour) = frame.colours().first() else {
            return;
        };
        let balanced = WHITE_BALANCE.apply(*colour);
        match sent {
            None => out.extend(static_colour(balanced)),
            Some(_) => out.extend(colour_writes(balanced)),
        }
    }

    fn restore(&self, out: &mut Vec<SmbusByteWrite>) {
        out.extend(restore(&self.before));
    }
}

/// Encodes putting back a state read earlier: its colour, then its mode and external control flag.
///
/// With external control off the flag is written before the mode, as OpenRGB
/// does for every mode; with it on, the mode (when it is not
/// [`Mode::External`]) is written first and the flag last, as OpenRGB's
/// external control mode writes only the flag. [`Mode::External`] is never
/// written. Brightness is not written.
#[must_use]
pub fn restore(previous: &NitroState) -> Vec<SmbusByteWrite> {
    let mut writes = Vec::with_capacity(5);
    writes.extend(colour_writes(previous.colour));
    let mode = mode_write(previous.mode);
    match previous.external {
        ExternalControl::Off => {
            writes.push(external_write(ExternalControl::Off));
            writes.extend(mode);
        }
        ExternalControl::On => {
            writes.extend(mode);
            writes.push(external_write(ExternalControl::On));
        }
    }
    writes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the id table holds exactly the owner's card.
    ///
    /// # Panics
    ///
    /// When an id differs from `PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2`.
    #[test]
    fn id_table_holds_the_owners_card() {
        let [ids] = ID_TABLE;
        assert_eq!(ids.vendor, PciVendorId(0x1002));
        assert_eq!(ids.device, PciDeviceId(0x7550));
        assert_eq!(ids.subsystem_vendor, PciSubsystemVendorId(0x1DA2));
        assert_eq!(ids.subsystem_device, PciSubsystemDeviceId(0xE489));
    }

    /// Checks that the read requests name address 0x28 and the documented registers, in state order.
    ///
    /// # Panics
    ///
    /// When a request differs from the documented transfer.
    #[test]
    fn read_requests_match_the_documented_registers() {
        let requests = Register::STATE.map(read_request);
        let registers = requests.map(|r| r.register);
        assert_eq!(
            registers,
            [0x10, 0x0F, 0x1A, 0x1B, 0x1C, 0x3E].map(I2cRegister)
        );
        assert!(requests.iter().all(|r| r.address == I2cAddress(0x28)));
    }

    /// Checks that the mode list holds every variant once and round-trips every byte.
    ///
    /// # Panics
    ///
    /// When a mode is missing, repeated, or a byte maps to the wrong mode.
    #[test]
    fn modes_are_complete_and_round_trip() {
        let index = |mode: Mode| match mode {
            Mode::Rainbow => 0,
            Mode::Runway => 1,
            Mode::ColourCycle => 2,
            Mode::Serial => 3,
            Mode::SapphireBlue => 4,
            Mode::AudioVisualisation => 5,
            Mode::Custom => 6,
            Mode::Off => 7,
            Mode::External => 8,
        };
        let indices: Vec<usize> = Mode::ALL.iter().map(|&m| index(m)).collect();
        assert_eq!(indices, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        let named: Vec<u8> = (0..=u8::MAX)
            .filter(|&b| Mode::from_byte(b).is_some())
            .collect();
        assert_eq!(
            named,
            [0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0xFF]
        );
        assert_eq!(Mode::from_byte(0x06), Some(Mode::Custom));
        assert_eq!(Mode::from_byte(0xFF), Some(Mode::External));
    }

    /// Checks that a custom-mode reply parses with each colour channel from its own register.
    ///
    /// # Panics
    ///
    /// When the parse differs.
    #[test]
    fn state_parses_mode_flag_colour_and_brightness() {
        let state = parse_state(&[0x06, 0x00, 0x12, 0x34, 0x56, 0x7F]).unwrap();
        assert_eq!(
            state,
            NitroState {
                mode: Mode::Custom,
                external: ExternalControl::Off,
                colour: Rgb8::new(0x12, 0x34, 0x56),
                brightness: RawBrightness(0x7F),
            }
        );
        let external = parse_state(&[0xFF, 0x01, 0xA0, 0xB0, 0xC0, 0x00]).unwrap();
        assert_eq!(external.mode, Mode::External);
        assert_eq!(external.external, ExternalControl::On);
        assert_eq!(external.colour, Rgb8::new(0xA0, 0xB0, 0xC0));
    }

    /// Checks that too few or too many bytes are refused.
    ///
    /// # Panics
    ///
    /// When a wrong length parses.
    #[test]
    fn wrong_lengths_are_refused() {
        assert_eq!(
            parse_state(&[0x06, 0x00, 0x12, 0x34, 0x56]),
            Err(StateError::WrongLength {
                expected: 6,
                got: 5
            })
        );
        assert_eq!(
            parse_state(&[0x06, 0x00, 0x12, 0x34, 0x56, 0x7F, 0x00]),
            Err(StateError::WrongLength {
                expected: 6,
                got: 7
            })
        );
        assert_eq!(
            parse_state(&[]),
            Err(StateError::WrongLength {
                expected: 6,
                got: 0
            })
        );
    }

    /// Checks that a mode byte no source names is refused.
    ///
    /// # Panics
    ///
    /// When it parses.
    #[test]
    fn unknown_modes_are_refused() {
        assert_eq!(
            parse_state(&[0x08, 0x00, 0x12, 0x34, 0x56, 0x7F]),
            Err(StateError::UnknownMode { byte: 0x08 })
        );
    }

    /// Checks that an external control byte other than 0 or 1 is refused.
    ///
    /// # Panics
    ///
    /// When it parses.
    #[test]
    fn bad_external_control_is_refused() {
        assert_eq!(
            parse_state(&[0x06, 0x02, 0x12, 0x34, 0x56, 0x7F]),
            Err(StateError::BadExternalControl { byte: 0x02 })
        );
    }

    /// Returns the (register, value) pairs of `writes`, checking each goes to address 0x28.
    ///
    /// # Panics
    ///
    /// When a write goes to another address.
    fn pairs(writes: &[SmbusByteWrite]) -> Vec<(u8, u8)> {
        assert!(writes.iter().all(|w| w.address == I2cAddress(0x28)));
        writes.iter().map(|w| (w.register.0, w.value)).collect()
    }

    /// Checks that a static colour writes flag off, mode custom, then each channel to its own register.
    ///
    /// # Panics
    ///
    /// When the writes differ.
    #[test]
    fn static_colour_matches_the_documented_writes() {
        let writes = static_colour(Rgb8::new(0x12, 0x34, 0x56));
        assert_eq!(
            pairs(&writes),
            [
                (0x0F, 0x00),
                (0x10, 0x06),
                (0x1A, 0x12),
                (0x1B, 0x34),
                (0x1C, 0x56)
            ]
        );
    }

    /// Checks that each release writes flag off then that effect's mode, never 0xFF.
    ///
    /// # Panics
    ///
    /// When the writes differ or an effect is missing or repeated.
    #[test]
    fn release_writes_flag_off_then_the_effect() {
        let written: Vec<Vec<(u8, u8)>> = HardwareEffect::ALL
            .iter()
            .map(|&e| pairs(&release(e)))
            .collect();
        assert_eq!(
            written,
            [
                [(0x0F, 0x00), (0x10, 0x00)],
                [(0x0F, 0x00), (0x10, 0x01)],
                [(0x0F, 0x00), (0x10, 0x02)],
                [(0x0F, 0x00), (0x10, 0x03)],
                [(0x0F, 0x00), (0x10, 0x04)],
                [(0x0F, 0x00), (0x10, 0x07)],
            ]
        );
        let names: Vec<&str> = HardwareEffect::ALL.iter().map(|e| e.name()).collect();
        assert_eq!(
            names,
            [
                "rainbow",
                "runway",
                "colour-cycle",
                "serial",
                "sapphire-blue",
                "off"
            ]
        );
    }

    /// Checks that a restore puts back colour, then flag and mode in OpenRGB's order, and never writes 0xFF.
    ///
    /// # Panics
    ///
    /// When the writes differ.
    #[test]
    fn restore_writes_back_what_was_read() {
        let rainbow = NitroState {
            mode: Mode::Rainbow,
            external: ExternalControl::Off,
            colour: Rgb8::new(0x21, 0x43, 0x65),
            brightness: RawBrightness(0x99),
        };
        assert_eq!(
            pairs(&restore(&rainbow)),
            [
                (0x1A, 0x21),
                (0x1B, 0x43),
                (0x1C, 0x65),
                (0x0F, 0x00),
                (0x10, 0x00)
            ]
        );
        let synced = NitroState {
            mode: Mode::External,
            external: ExternalControl::On,
            ..rainbow
        };
        assert_eq!(
            pairs(&restore(&synced)),
            [(0x1A, 0x21), (0x1B, 0x43), (0x1C, 0x65), (0x0F, 0x01)]
        );
        let custom_synced = NitroState {
            mode: Mode::Custom,
            ..synced
        };
        assert_eq!(
            pairs(&restore(&custom_synced)),
            [
                (0x1A, 0x21),
                (0x1B, 0x43),
                (0x1C, 0x65),
                (0x10, 0x06),
                (0x0F, 0x01)
            ]
        );
    }

    /// Checks the provisional white balance: white becomes the owner's 15, 25, 255, each
    /// channel scales on its own and rounds to the nearest step, and black stays black.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn white_balance_scales_each_channel() {
        let apply = |r, g, b| WHITE_BALANCE.apply(Rgb8::new(r, g, b));
        assert_eq!(apply(255, 255, 255), Rgb8::new(15, 25, 255));
        assert_eq!(apply(200, 100, 40), Rgb8::new(12, 10, 40));
        assert_eq!(apply(255, 0, 0), Rgb8::new(15, 0, 0));
        assert_eq!(apply(0, 0, 0), Rgb8::BLACK);
    }

    /// Checks the card driver: the first frame sets custom mode and the balanced colour, a
    /// later one writes only the three colour registers, and a restore puts back the state
    /// read before.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_card_shows_one_balanced_colour() {
        let before = NitroState {
            mode: Mode::Rainbow,
            external: ExternalControl::Off,
            colour: Rgb8::new(0x00, 0x0C, 0xFF),
            brightness: RawBrightness(0x04),
        };
        let card = Card::new(before);
        let white = UnitColours::new(&[Rgb8::new(255, 255, 255)]).unwrap();
        let mut out = Vec::new();
        card.encode(None, &white, &mut out);
        assert_eq!(
            pairs(&out),
            [
                (0x0F, 0x00),
                (0x10, 0x06),
                (0x1A, 0x0F),
                (0x1B, 0x19),
                (0x1C, 0xFF)
            ]
        );
        out.clear();
        let blue = UnitColours::new(&[Rgb8::new(0, 0, 0x80)]).unwrap();
        card.encode(Some(&white), &blue, &mut out);
        assert_eq!(pairs(&out), [(0x1A, 0x00), (0x1B, 0x00), (0x1C, 0x80)]);
        out.clear();
        card.restore(&mut out);
        assert_eq!(
            pairs(&out),
            [
                (0x1A, 0x00),
                (0x1B, 0x0C),
                (0x1C, 0xFF),
                (0x0F, 0x00),
                (0x10, 0x00)
            ]
        );
    }
}
