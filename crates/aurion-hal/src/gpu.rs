//! Display adapters by PCI id, and the errors of GPU I2C access through AMD's ADL.
//!
//! Everything here is pure; the Windows calls live in `gpu_win`.

use std::fmt;
use std::io;

use aurion_core::{
    I2cAddress, PciDeviceId, PciIds, PciSubsystemDeviceId, PciSubsystemVendorId, PciVendorId,
};
use thiserror::Error;

/// The PCI bus a device sits on, as Windows reports it in `DEVPKEY_Device_BusNumber`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PciBus(pub u32);

/// An adapter index in ADL; one GPU may have several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdlIndex(pub i32);

/// A present display adapter on the PCI bus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayAdapter {
    /// Its Windows device instance id, for example `PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0\6&...`.
    pub instance_id: String,
    /// The ids parsed from the instance id.
    pub ids: PciIds,
    /// The bus it sits on.
    pub bus: PciBus,
}

/// A display adapter whose four ids are in a driver's id table: the only adapter GPU I2C opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedCard(DisplayAdapter);

impl MatchedCard {
    /// Returns `adapter` when its ids are in `table`, else `None`.
    #[must_use]
    pub fn of(adapter: DisplayAdapter, table: &[PciIds]) -> Option<Self> {
        table.contains(&adapter.ids).then_some(Self(adapter))
    }

    /// Returns the adapter.
    #[must_use]
    pub const fn adapter(&self) -> &DisplayAdapter {
        &self.0
    }
}

/// The display adapters found, and the ones that could not be read as PCI adapters.
#[derive(Debug, Default)]
pub struct AdapterList {
    /// PCI display adapters, in OS order.
    pub adapters: Vec<DisplayAdapter>,
    /// Display-class devices whose ids or bus could not be read, with why.
    pub refused: Vec<(String, GpuError)>,
}

/// A field of a PCI hardware id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PciField {
    /// `VEN_` and four hex digits.
    Vendor,
    /// `DEV_` and four hex digits.
    Device,
    /// `SUBSYS_` and eight hex digits: subsystem id, then subsystem vendor id.
    Subsystem,
}

impl PciField {
    /// Returns the field's prefix in a hardware id.
    const fn prefix(self) -> &'static str {
        match self {
            Self::Vendor => "VEN_",
            Self::Device => "DEV_",
            Self::Subsystem => "SUBSYS_",
        }
    }

    /// Returns how many hex digits follow the prefix.
    const fn digits(self) -> usize {
        match self {
            Self::Vendor | Self::Device => 4,
            Self::Subsystem => 8,
        }
    }
}

/// Why a device instance id does not name a PCI card.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PciIdError {
    /// The id does not start with `PCI\`.
    #[error("not a PCI device id")]
    NotPci,
    /// The hardware id has no such field.
    #[error("no {} field", .0.prefix())]
    Missing(PciField),
    /// The field is not exactly its number of hex digits.
    #[error("{} field is not {} hex digits", .0.prefix(), .0.digits())]
    BadHex(PciField),
}

/// An ADL call Aurion makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdlCall {
    /// `ADL2_Main_Control_Create`.
    Create,
    /// `ADL2_Adapter_NumberOfAdapters_Get`.
    CountAdapters,
    /// `ADL2_Adapter_AdapterInfo_Get`.
    AdapterInfo,
    /// `ADL2_Display_WriteAndReadI2C`.
    WriteAndReadI2c,
}

impl fmt::Display for AdlCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Create => "ADL2_Main_Control_Create",
            Self::CountAdapters => "ADL2_Adapter_NumberOfAdapters_Get",
            Self::AdapterInfo => "ADL2_Adapter_AdapterInfo_Get",
            Self::WriteAndReadI2c => "ADL2_Display_WriteAndReadI2C",
        })
    }
}

/// Why a display adapter lookup or a GPU I2C transfer failed.
#[derive(Debug, Error)]
pub enum GpuError {
    /// This platform has no GPU I2C backend yet.
    #[error("GPU I2C access is not implemented on this platform")]
    Unsupported,
    /// The config manager could not list display adapters.
    #[error("listing display adapters failed with config manager code {code:#x}")]
    List {
        /// The `CONFIGRET` returned.
        code: u32,
    },
    /// The config manager could not find a listed device or read its bus number.
    #[error("reading the bus number failed with config manager code {code:#x}")]
    BusNumber {
        /// The `CONFIGRET` returned.
        code: u32,
    },
    /// The bus number property had an unexpected type or size.
    #[error("bus number property has type {kind:#x} and {size} bytes")]
    BusNumberShape {
        /// The `DEVPROPTYPE` returned.
        kind: u32,
        /// Bytes returned.
        size: u32,
    },
    /// The device instance id does not name a PCI card.
    #[error(transparent)]
    PciId(#[from] PciIdError),
    /// `atiadlxx.dll` could not be loaded from `System32`.
    #[error("loading atiadlxx.dll failed: {0}")]
    Library(io::Error),
    /// `atiadlxx.dll` lacks a function Aurion needs.
    #[error("atiadlxx.dll does not export {0}")]
    MissingExport(&'static str),
    /// An ADL call returned something other than `ADL_OK`.
    #[error("{call} returned ADL status {status}")]
    Adl {
        /// The call.
        call: AdlCall,
        /// The status it returned (`adl_defines.h`, `ADL_ERR_*`).
        status: i32,
    },
    /// ADL reported a negative adapter count or more than Aurion reads.
    #[error("ADL reported {count} adapters, Aurion reads 1 to {max}")]
    AdapterCount {
        /// The count ADL gave.
        count: i32,
        /// The most Aurion reads.
        max: usize,
    },
    /// No ADL adapter sits on the adapter's bus with the adapter's ids.
    #[error("no ADL adapter on bus {bus} has ids {ids}", bus = .bus.0)]
    NotInAdl {
        /// The ids looked for.
        ids: PciIds,
        /// The bus looked on.
        bus: PciBus,
    },
    /// A transfer's data is empty or longer than ADL takes in one call.
    #[error("I2C transfer of {len} bytes, ADL takes 1 to {max}")]
    DataSize {
        /// Bytes given.
        len: usize,
        /// The most ADL takes (`ADL_DL_I2C_MAXDATASIZE`).
        max: usize,
    },
    /// The I2C address does not fit in 7 bits.
    #[error("I2C address {0} does not fit in 7 bits")]
    Address(I2cAddress),
    /// A transfer named another address than the one the line was opened for.
    #[error("a transfer to {asked} on a line opened for {fixed} only")]
    OtherAddress {
        /// The address fixed at open.
        fixed: I2cAddress,
        /// The address the transfer named.
        asked: I2cAddress,
    },
}

/// Reads the hex field `field` from the `&`-separated parts of a hardware id.
///
/// # Errors
///
/// [`PciIdError::Missing`] when no part starts with the field's prefix,
/// [`PciIdError::BadHex`] when its value is not exactly its number of hex digits.
fn hex_field(parts: &str, field: PciField) -> Result<u32, PciIdError> {
    let digits = parts
        .split('&')
        .find_map(|part| part.strip_prefix(field.prefix()))
        .ok_or(PciIdError::Missing(field))?;
    if digits.len() != field.digits() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(PciIdError::BadHex(field));
    }
    u32::from_str_radix(digits, 16).map_err(|_| PciIdError::BadHex(field))
}

/// Parses the PCI ids from a device instance id or hardware id, `PCI\VEN_v&DEV_d&SUBSYS_sn...`.
///
/// `SUBSYS_` holds the subsystem id in its first four digits and the
/// subsystem vendor id in its last four (Microsoft Learn, "Identifiers for PCI
/// Devices"). Only the hardware-id part before the next `\` is read.
///
/// # Errors
///
/// [`PciIdError`] naming the first field that is missing or malformed.
pub fn parse_pci_ids(id: &str) -> Result<PciIds, PciIdError> {
    let rest = id
        .get(..4)
        .filter(|head| head.eq_ignore_ascii_case("PCI\\"))
        .and_then(|_| id.get(4..))
        .ok_or(PciIdError::NotPci)?;
    let upper = rest
        .split('\\')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let narrow = |value: u32, field| u16::try_from(value).map_err(|_| PciIdError::BadHex(field));
    let subsystem = hex_field(&upper, PciField::Subsystem)?;
    let [s_hi, s_lo, n_hi, n_lo] = subsystem.to_be_bytes();
    Ok(PciIds {
        vendor: PciVendorId(narrow(
            hex_field(&upper, PciField::Vendor)?,
            PciField::Vendor,
        )?),
        device: PciDeviceId(narrow(
            hex_field(&upper, PciField::Device)?,
            PciField::Device,
        )?),
        subsystem_device: PciSubsystemDeviceId(u16::from_be_bytes([s_hi, s_lo])),
        subsystem_vendor: PciSubsystemVendorId(u16::from_be_bytes([n_hi, n_lo])),
    })
}

/// One adapter as ADL lists it, reduced to what matching needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AdlEntry {
    /// The ADL index.
    pub(crate) index: AdlIndex,
    /// `iBusNumber`.
    pub(crate) bus: i32,
    /// The ids parsed from `strPNPString`.
    pub(crate) ids: Result<PciIds, PciIdError>,
}

/// Returns the lowest ADL index on `adapter`'s bus whose PNP string carries `adapter`'s ids.
pub(crate) fn adl_index_for(entries: &[AdlEntry], adapter: &DisplayAdapter) -> Option<AdlIndex> {
    entries
        .iter()
        .filter(|e| u32::try_from(e.bus).is_ok_and(|bus| bus == adapter.bus.0))
        .filter(|e| e.ids.as_ref().is_ok_and(|ids| *ids == adapter.ids))
        .map(|e| e.index)
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's card as Windows lists it.
    const OWNER: &str = "PCI\\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0\\6&2A3B4C5D&0&00000019";

    /// Returns the owner's card's ids, written out.
    fn owner_ids() -> PciIds {
        PciIds {
            vendor: PciVendorId(0x1002),
            device: PciDeviceId(0x7550),
            subsystem_vendor: PciSubsystemVendorId(0x1DA2),
            subsystem_device: PciSubsystemDeviceId(0xE489),
        }
    }

    /// Checks that the subsystem field splits into device then vendor.
    ///
    /// # Panics
    ///
    /// When the parse differs.
    #[test]
    fn instance_ids_parse_with_subsystem_device_first() {
        assert_eq!(parse_pci_ids(OWNER), Ok(owner_ids()));
        let lower = "pci\\ven_1002&dev_7550&subsys_e4891da2&rev_c0";
        assert_eq!(parse_pci_ids(lower), Ok(owner_ids()));
    }

    /// Checks that non-PCI ids are refused.
    ///
    /// # Panics
    ///
    /// When one parses.
    #[test]
    fn non_pci_ids_are_refused() {
        assert_eq!(
            parse_pci_ids("ROOT\\BasicDisplay\\0000"),
            Err(PciIdError::NotPci)
        );
        assert_eq!(parse_pci_ids("PC"), Err(PciIdError::NotPci));
        assert_eq!(parse_pci_ids(""), Err(PciIdError::NotPci));
    }

    /// Checks that a missing field is named.
    ///
    /// # Panics
    ///
    /// When the error differs.
    #[test]
    fn missing_fields_are_named() {
        assert_eq!(
            parse_pci_ids("PCI\\VEN_1002&DEV_7550&REV_C0"),
            Err(PciIdError::Missing(PciField::Subsystem))
        );
        assert_eq!(
            parse_pci_ids("PCI\\DEV_7550&SUBSYS_E4891DA2"),
            Err(PciIdError::Missing(PciField::Vendor))
        );
        assert_eq!(
            parse_pci_ids("PCI\\VEN_1002\\DEV_7550&SUBSYS_E4891DA2"),
            Err(PciIdError::Missing(PciField::Subsystem))
        );
    }

    /// Checks that short, long or non-hex fields are refused.
    ///
    /// # Panics
    ///
    /// When one parses.
    #[test]
    fn malformed_fields_are_refused() {
        assert_eq!(
            parse_pci_ids("PCI\\VEN_102&DEV_7550&SUBSYS_E4891DA2"),
            Err(PciIdError::BadHex(PciField::Vendor))
        );
        assert_eq!(
            parse_pci_ids("PCI\\VEN_1002&DEV_7550&SUBSYS_E4891DA20"),
            Err(PciIdError::BadHex(PciField::Subsystem))
        );
        assert_eq!(
            parse_pci_ids("PCI\\VEN_1002&DEV_75G0&SUBSYS_E4891DA2"),
            Err(PciIdError::BadHex(PciField::Device))
        );
        assert_eq!(
            parse_pci_ids("PCI\\VEN_+002&DEV_7550&SUBSYS_E4891DA2"),
            Err(PciIdError::BadHex(PciField::Vendor))
        );
    }

    /// Checks that the lowest index on the right bus with the right ids is picked, and nothing else.
    ///
    /// # Panics
    ///
    /// When the pick differs.
    #[test]
    fn adl_match_needs_bus_and_ids() {
        let adapter = DisplayAdapter {
            instance_id: OWNER.to_owned(),
            ids: owner_ids(),
            bus: PciBus(3),
        };
        let other_ids = PciIds {
            subsystem_device: PciSubsystemDeviceId(0xE490),
            ..owner_ids()
        };
        let entry = |index, bus, ids| AdlEntry {
            index: AdlIndex(index),
            bus,
            ids,
        };
        let entries = [
            entry(0, 1, Ok(owner_ids())),
            entry(1, 3, Ok(other_ids)),
            entry(2, 3, Err(PciIdError::NotPci)),
            entry(5, 3, Ok(owner_ids())),
            entry(4, 3, Ok(owner_ids())),
            entry(6, -3, Ok(owner_ids())),
        ];
        assert_eq!(adl_index_for(&entries, &adapter), Some(AdlIndex(4)));
        assert_eq!(adl_index_for(&entries[..4], &adapter), Some(AdlIndex(5)));
        assert_eq!(adl_index_for(&entries[..3], &adapter), None);
    }
}
