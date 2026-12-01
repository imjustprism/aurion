//! Hardware access for Aurion: HID enumeration and transfers, GPU I2C, and device pacing.
//!
//! The only crate that calls the operating system. Platform code sits behind
//! `cfg(windows)`; on other platforms every call returns
//! [`HidError::Unsupported`] or [`GpuError::Unsupported`] until their backends land.

use std::fmt;
use std::io;

use aurion_core::{HidId, ProductId, ReportKind, Usage, UsagePage, VendorId};
use thiserror::Error;

#[cfg(windows)]
mod claim_win;
#[cfg(windows)]
mod console_win;
pub mod frame;
#[cfg(windows)]
mod frame_win;
pub mod gpu;
#[cfg(windows)]
mod gpu_win;
pub mod link;
#[cfg(windows)]
mod overlapped;
pub mod pacing;
pub mod pipe;
#[cfg(windows)]
mod pipe_win;
#[cfg(windows)]
mod session_win;
#[cfg(windows)]
mod win;

pub use gpu::{
    AdapterList, AdlIndex, DisplayAdapter, GpuError, MatchedCard, PciBus, parse_pci_ids,
};
#[cfg(windows)]
pub use gpu_win::{AdlI2c, display_adapters};

/// Lists every present PCI display adapter.
///
/// # Errors
///
/// Always [`GpuError::Unsupported`] on this platform.
#[cfg(not(windows))]
pub fn display_adapters() -> Result<AdapterList, GpuError> {
    Err(GpuError::Unsupported)
}

/// A HID interface's OS path, as UTF-16 with its terminating NUL.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct HidPath(Vec<u16>);

impl HidPath {
    /// Returns the path as UTF-16 with its terminating NUL, ready for the OS.
    #[must_use]
    pub fn as_wide(&self) -> &[u16] {
        &self.0
    }
}

impl fmt::Display for HidPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = self.0.split(|&c| c == 0).next().unwrap_or_default();
        f.write_str(&String::from_utf16_lossy(text))
    }
}

impl fmt::Debug for HidPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HidPath({self})")
    }
}

/// Splits a NUL-separated, double-NUL-terminated UTF-16 list into paths.
#[must_use]
pub fn split_path_list(list: &[u16]) -> Vec<HidPath> {
    list.split(|&c| c == 0)
        .filter(|piece| !piece.is_empty())
        .map(|piece| {
            let mut path = Vec::with_capacity(piece.len() + 1);
            path.extend_from_slice(piece);
            path.push(0);
            HidPath(path)
        })
        .collect()
}

/// Lengths of a HID interface's reports in bytes, report id included; 0 means it has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct ReportLengths {
    /// Input report length.
    pub input: usize,
    /// Output report length.
    pub output: usize,
    /// Feature report length.
    pub feature: usize,
}

impl ReportLengths {
    /// Returns the length of reports of `kind`.
    #[must_use]
    pub const fn of(self, kind: ReportKind) -> usize {
        match kind {
            ReportKind::Output => self.output,
            ReportKind::Feature => self.feature,
        }
    }
}

/// What the OS reports about one HID interface (one top-level collection).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidInfo {
    /// The interface's OS path.
    pub path: HidPath,
    /// USB vendor id.
    pub vendor: VendorId,
    /// USB product id.
    pub product: ProductId,
    /// Usage page of the top-level collection.
    pub usage_page: UsagePage,
    /// Usage of the top-level collection.
    pub usage: Usage,
    /// Report lengths of the collection.
    pub lengths: ReportLengths,
    /// Product string, when the device answers with one.
    pub product_name: Option<String>,
}

impl HidInfo {
    /// Returns whether this interface is the collection `id` names.
    #[must_use]
    pub fn is(&self, id: HidId) -> bool {
        (self.vendor, self.product, self.usage_page, self.usage)
            == (id.vendor, id.product, id.usage_page, id.usage)
    }
}

/// The HID interfaces found, and the ones that could not be queried.
#[derive(Debug, Default)]
pub struct Enumeration {
    /// Interfaces queried successfully, in OS order.
    pub devices: Vec<HidInfo>,
    /// Interfaces the OS listed but that refused a query, with why.
    pub refused: Vec<(HidPath, HidError)>,
}

/// An OS call on a HID interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    /// Opening the interface.
    Open,
    /// Reading vendor and product ids.
    Attributes,
    /// Reading the collection's capabilities.
    Capabilities,
    /// Writing an output report.
    WriteOutput,
    /// Sending a feature report.
    SetFeature,
    /// Reading a feature report.
    GetFeature,
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Open => "open",
            Self::Attributes => "read attributes",
            Self::Capabilities => "read capabilities",
            Self::WriteOutput => "write output report",
            Self::SetFeature => "set feature report",
            Self::GetFeature => "get feature report",
        })
    }
}

/// Why a HID call failed.
#[derive(Debug, Error)]
pub enum HidError {
    /// This platform has no HID backend yet.
    #[error("HID access is not implemented on this platform")]
    Unsupported,
    /// The OS could not list HID interfaces.
    #[error("listing HID interfaces failed with config manager code {code:#x}")]
    List {
        /// The `CONFIGRET` the config manager returned.
        code: u32,
    },
    /// An OS call on one interface failed.
    #[error("{operation} on {path} failed: {source}")]
    Io {
        /// The call that failed.
        operation: Operation,
        /// The interface it was made on.
        path: HidPath,
        /// The OS error.
        source: io::Error,
    },
    /// A report is longer than the device's report of that kind.
    #[error("{kind} report of {len} bytes, the device takes {max}")]
    TooLong {
        /// The report kind.
        kind: ReportKind,
        /// Bytes in the report given.
        len: usize,
        /// The device's report length.
        max: usize,
    },
    /// The device has no reports of that kind.
    #[error("the device has no {kind} reports")]
    NoReport {
        /// The report kind.
        kind: ReportKind,
    },
    /// The OS wrote fewer bytes than the report holds.
    #[error("wrote {written} of {len} bytes")]
    ShortWrite {
        /// Bytes the OS wrote.
        written: usize,
        /// Bytes in the report.
        len: usize,
    },
    /// A transfer did not finish in time and was cancelled; the device is gone or stuck.
    #[error("{operation} on {path} did not finish in time")]
    TimedOut {
        /// The call that took too long.
        operation: Operation,
        /// The interface it was made on.
        path: HidPath,
    },
    /// An earlier cancelled transfer never ended, so the interface takes no more.
    #[error("{path} stopped answering and was given up")]
    Abandoned {
        /// The interface.
        path: HidPath,
    },
}

/// Copies `report` into `buf` zero-padded to the device's `max` length for `kind`.
///
/// # Errors
///
/// [`HidError::NoReport`] when `max` is 0, [`HidError::TooLong`] when `report` is longer than `max`.
pub fn pad_report(
    report: &[u8],
    kind: ReportKind,
    max: usize,
    buf: &mut Vec<u8>,
) -> Result<(), HidError> {
    if max == 0 {
        return Err(HidError::NoReport { kind });
    }
    if report.len() > max {
        return Err(HidError::TooLong {
            kind,
            len: report.len(),
            max,
        });
    }
    buf.clear();
    buf.extend_from_slice(report);
    buf.resize(max, 0);
    Ok(())
}

#[cfg(windows)]
pub use win::{HidDevice, enumerate};

/// Lists every present HID interface.
///
/// # Errors
///
/// Always [`HidError::Unsupported`] on this platform.
#[cfg(not(windows))]
pub fn enumerate() -> Result<Enumeration, HidError> {
    Err(HidError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// Checks that path list splits on nul and keeps terminators.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn path_list_splits_on_nul_and_keeps_terminators() {
        let mut list = wide("\\\\?\\hid#a");
        list.push(0);
        list.extend(wide("\\\\?\\hid#b"));
        list.extend([0, 0]);
        let paths = split_path_list(&list);
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0].to_string(), "\\\\?\\hid#a");
        assert_eq!(paths[1].as_wide().last(), Some(&0));
        assert_eq!(split_path_list(&[0, 0]), Vec::new());
    }

    /// Checks that reports pad to the device length.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reports_pad_to_the_device_length() {
        let mut buf = Vec::new();
        pad_report(&[0xE0, 0x10], ReportKind::Output, 5, &mut buf).unwrap();
        assert_eq!(buf, [0xE0, 0x10, 0, 0, 0]);
    }

    /// Checks that reports too long or without a kind are refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reports_too_long_or_without_a_kind_are_refused() {
        let mut buf = Vec::new();
        let long = pad_report(&[1, 2, 3], ReportKind::Feature, 2, &mut buf);
        assert!(matches!(
            long,
            Err(HidError::TooLong { len: 3, max: 2, .. })
        ));
        let none = pad_report(&[1], ReportKind::Output, 0, &mut buf);
        assert!(matches!(
            none,
            Err(HidError::NoReport {
                kind: ReportKind::Output
            })
        ));
    }
}
