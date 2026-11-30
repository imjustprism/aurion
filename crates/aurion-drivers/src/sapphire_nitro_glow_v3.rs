//! Sapphire Nitro Glow V3: the lighting controller on Sapphire NITRO+ Radeon cards, on the GPU's I2C bus.
//!
//! Protocol reference: `docs/protocols/sapphire-nitro-glow-v3.md`. The
//! controller is one byte-wide register file at one 7-bit address, read with
//! SMBus read-byte-data transfers. Facts come from OpenRGB (GPL-2.0-or-later,
//! facts only) and the owner's machine; that file names each line.

use std::time::Duration;

use aurion_core::{
    I2cAddress, I2cRegister, PciDeviceId, PciIds, PciSubsystemDeviceId, PciSubsystemVendorId,
    PciVendorId, Rgb8, SmbusByteRead,
};
use thiserror::Error;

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
}
