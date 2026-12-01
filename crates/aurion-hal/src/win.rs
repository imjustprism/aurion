//! Windows HID backend: config manager enumeration and `hid.dll` transfers.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to the Windows HID API"
)]

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use aurion_core::{ProductId, ReportId, ReportKind, Usage, UsagePage, VendorId};
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetAttributes,
    HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetProductString, HidP_GetCaps,
    PHIDP_PREPARSED_DATA,
};

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, WriteFile,
};
use windows::Win32::System::IO::{DeviceIoControl, OVERLAPPED};
use windows::core::{GUID, PCWSTR};

use crate::overlapped::{Overlapped, Stalled};
use crate::{Enumeration, HidError, HidInfo, HidPath, Operation, ReportLengths, pad_report};

/// Times the interface list is re-read when it grows between sizing and reading it.
const LIST_RETRIES: usize = 4;
/// UTF-16 units in a product string buffer: the 126 characters USB allows, plus NUL.
const PRODUCT_UNITS: usize = 127;
/// The longest one report transfer may take: a USB control or interrupt transfer takes
/// milliseconds, so a second means the device is gone or stuck.
const TRANSFER_WAIT: Duration = Duration::from_secs(1);
/// `IOCTL_HID_SET_FEATURE`, `HID_IN_CTL_CODE(100)` in the WDK's `hidclass.h`.
///
/// `CTL_CODE` of device type `FILE_DEVICE_KEYBOARD` (0x0B), function 100, `METHOD_IN_DIRECT` (1),
/// `FILE_ANY_ACCESS` (0), that is `(0x0B << 16) | (100 << 2) | 1`.
const IOCTL_HID_SET_FEATURE: u32 = (0x0B << 16) | (100 << 2) | 1;
/// `IOCTL_HID_GET_FEATURE`, `HID_OUT_CTL_CODE(100)` in `hidclass.h`: as
/// [`IOCTL_HID_SET_FEATURE`] with `METHOD_OUT_DIRECT` (2).
const IOCTL_HID_GET_FEATURE: u32 = (0x0B << 16) | (100 << 2) | 2;

/// How an interface is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    /// No read or write access: enough for attributes and capabilities, and allowed on keyboards and mice.
    Query,
    /// Read and write access, for transfers, shared with no other open: one process drives a
    /// device at a time.
    ReadWrite,
}

/// Returns an [`HidError::Io`] for `operation` on `path` from the thread's last OS error.
fn last_error(operation: Operation, path: &HidPath) -> HidError {
    HidError::Io {
        operation,
        path: path.clone(),
        source: io::Error::last_os_error(),
    }
}

/// Returns `n` as a `u32` buffer length for the OS.
///
/// # Errors
///
/// [`HidError::Io`] with `InvalidInput` when `n` does not fit a `u32`.
fn os_len(n: usize, operation: Operation, path: &HidPath) -> Result<u32, HidError> {
    u32::try_from(n).map_err(|_| HidError::Io {
        operation,
        path: path.clone(),
        source: io::Error::from(io::ErrorKind::InvalidInput),
    })
}

/// Returns the raw handle of `handle` for a Win32 call.
fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

/// Opens the interface at `path`.
///
/// # Errors
///
/// [`HidError::Io`] when the OS refuses to open it.
fn open(path: &HidPath, access: Access) -> Result<OwnedHandle, HidError> {
    let (rights, share, flags) = match access {
        Access::Query => (
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            FILE_FLAGS_AND_ATTRIBUTES(0),
        ),
        Access::ReadWrite => (
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_MODE(0),
            FILE_FLAG_OVERLAPPED,
        ),
    };
    // SAFETY: the path is NUL-terminated UTF-16 that outlives the call.
    let opened = unsafe {
        CreateFileW(
            PCWSTR(path.as_wide().as_ptr()),
            rights,
            share,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
    };
    let handle = opened.map_err(|e| HidError::Io {
        operation: Operation::Open,
        path: path.clone(),
        source: e.into(),
    })?;
    // SAFETY: CreateFileW just returned this valid handle, and nothing else owns it.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

/// Lists the paths of every present HID interface.
///
/// # Errors
///
/// [`HidError::List`] when the config manager fails, or the list keeps growing
/// past [`LIST_RETRIES`] reads.
fn interface_paths() -> Result<Vec<HidPath>, HidError> {
    // SAFETY: HidD_GetHidGuid only fills in the GUID it returns.
    let guid: GUID = unsafe { HidD_GetHidGuid() };
    for _ in 0..LIST_RETRIES {
        let mut len = 0_u32;
        // SAFETY: `len` and `guid` outlive the call; a null device id lists every device.
        let sized = unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &raw mut len,
                &raw const guid,
                PCWSTR::null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if sized != CR_SUCCESS {
            return Err(HidError::List { code: sized.0 });
        }
        let units = usize::try_from(len).map_err(|_| HidError::List { code: sized.0 })?;
        let mut list = vec![0_u16; units];
        // SAFETY: `list` is writable for its whole length, which the call is told through the slice.
        let listed = unsafe {
            CM_Get_Device_Interface_ListW(
                &raw const guid,
                PCWSTR::null(),
                &mut list,
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if listed == CR_BUFFER_SMALL {
            continue;
        }
        if listed != CR_SUCCESS {
            return Err(HidError::List { code: listed.0 });
        }
        return Ok(crate::split_path_list(&list));
    }
    Err(HidError::List {
        code: CR_BUFFER_SMALL.0,
    })
}

/// Owns preparsed data and frees it on drop.
struct Preparsed(PHIDP_PREPARSED_DATA);

impl Drop for Preparsed {
    fn drop(&mut self) {
        // SAFETY: the data came from HidD_GetPreparsedData and is freed once, here.
        let freed = unsafe { HidD_FreePreparsedData(self.0) };
        debug_assert!(freed, "HidD_FreePreparsedData refused data it handed out");
    }
}

/// Reads the vendor and product ids of the interface behind `handle`.
///
/// # Errors
///
/// [`HidError::Io`] when the OS call fails.
fn attributes(handle: &OwnedHandle, path: &HidPath) -> Result<(VendorId, ProductId), HidError> {
    let size = os_len(size_of::<HIDD_ATTRIBUTES>(), Operation::Attributes, path)?;
    let mut attrs = HIDD_ATTRIBUTES {
        Size: size,
        ..HIDD_ATTRIBUTES::default()
    };
    // SAFETY: `attrs` is a writable HIDD_ATTRIBUTES whose Size field is set.
    if !unsafe { HidD_GetAttributes(raw(handle), &raw mut attrs) } {
        return Err(last_error(Operation::Attributes, path));
    }
    Ok((VendorId(attrs.VendorID), ProductId(attrs.ProductID)))
}

/// Reads the top-level collection's capabilities of the interface behind `handle`.
///
/// # Errors
///
/// [`HidError::Io`] when the OS has no preparsed data for it or cannot read its capabilities.
fn capabilities(handle: &OwnedHandle, path: &HidPath) -> Result<HIDP_CAPS, HidError> {
    let mut data = PHIDP_PREPARSED_DATA::default();
    // SAFETY: `data` is a writable slot the call fills with data we then own.
    if !unsafe { HidD_GetPreparsedData(raw(handle), &raw mut data) } {
        return Err(last_error(Operation::Capabilities, path));
    }
    let data = Preparsed(data);
    let mut caps = HIDP_CAPS::default();
    // SAFETY: `data` is live preparsed data and `caps` a writable HIDP_CAPS.
    let status = unsafe { HidP_GetCaps(data.0, &raw mut caps) };
    if status != HIDP_STATUS_SUCCESS {
        return Err(HidError::Io {
            operation: Operation::Capabilities,
            path: path.clone(),
            source: io::Error::other(format!("HidP_GetCaps returned {:#x}", status.0)),
        });
    }
    Ok(caps)
}

/// Reads the product string of the interface behind `handle`, or `None` when it has none.
fn product_string(handle: &OwnedHandle) -> Option<String> {
    let mut units = [0_u16; PRODUCT_UNITS];
    let bytes = u32::try_from(size_of_val(&units)).ok()?;
    // SAFETY: `units` is writable for `bytes` bytes.
    let ok =
        unsafe { HidD_GetProductString(raw(handle), units.as_mut_ptr().cast::<c_void>(), bytes) };
    let text = units.split(|&c| c == 0).next()?;
    (ok && !text.is_empty()).then(|| String::from_utf16_lossy(text))
}

/// Queries ids, usage and report lengths of the interface at `path`.
///
/// # Errors
///
/// [`HidError::Io`] when opening it or reading its attributes or capabilities fails.
fn query(path: HidPath) -> Result<HidInfo, HidError> {
    let handle = open(&path, Access::Query)?;
    let (vendor, product) = attributes(&handle, &path)?;
    let caps = capabilities(&handle, &path)?;
    let product_name = product_string(&handle);
    Ok(HidInfo {
        vendor,
        product,
        usage_page: UsagePage(caps.UsagePage),
        usage: Usage(caps.Usage),
        lengths: ReportLengths {
            input: usize::from(caps.InputReportByteLength),
            output: usize::from(caps.OutputReportByteLength),
            feature: usize::from(caps.FeatureReportByteLength),
        },
        product_name,
        path,
    })
}

/// Lists every present HID interface with its ids, usage and report lengths.
///
/// # Errors
///
/// [`HidError::List`] when the OS cannot list interfaces. An interface that
/// refuses a query is returned in [`Enumeration::refused`], not as an error.
pub fn enumerate() -> Result<Enumeration, HidError> {
    let mut found = Enumeration::default();
    for path in interface_paths()? {
        match query(path.clone()) {
            Ok(info) => found.devices.push(info),
            Err(error) => found.refused.push((path, error)),
        }
    }
    Ok(found)
}

/// An open HID interface that reports can be written to and read from, each transfer bounded
/// in time.
#[derive(Debug)]
pub struct HidDevice {
    /// The interface's handle, opened for overlapped reading and writing.
    handle: OwnedHandle,
    /// What enumeration reported about the interface.
    info: HidInfo,
    /// The transfer slot, whose buffer holds the padded report.
    io: Overlapped,
}

impl HidDevice {
    /// Opens the interface `info` describes for reading and writing.
    ///
    /// # Errors
    ///
    /// [`HidError::Io`] when the OS refuses to open it, for example because another program
    /// holds it exclusively.
    pub fn open(info: HidInfo) -> Result<Self, HidError> {
        let handle = open(&info.path, Access::ReadWrite)?;
        let capacity = info.lengths.output.max(info.lengths.feature);
        let io = Overlapped::new(capacity).map_err(|source| HidError::Io {
            operation: Operation::Open,
            path: info.path.clone(),
            source,
        })?;
        Ok(Self { handle, info, io })
    }

    /// Returns what enumeration reported about the interface.
    #[must_use]
    pub const fn info(&self) -> &HidInfo {
        &self.info
    }

    /// Runs one transfer that `start` begins with the slot's buffer, waiting at most
    /// [`TRANSFER_WAIT`]; returns the bytes moved.
    ///
    /// # Safety
    ///
    /// `start` must begin at most one overlapped transfer on the handle it is given, with only
    /// the buffer and `OVERLAPPED` pointer it is given.
    ///
    /// # Errors
    ///
    /// [`HidError::Io`], [`HidError::TimedOut`] or [`HidError::Abandoned`] as the transfer ends.
    unsafe fn transfer(
        &mut self,
        operation: Operation,
        start: impl FnOnce(HANDLE, &mut Vec<u8>, *mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> Result<u32, HidError> {
        let handle = raw(&self.handle);
        // SAFETY: `start` begins one transfer on `handle`, which `self` keeps open.
        let ended = unsafe {
            self.io.run(handle, TRANSFER_WAIT, |buf, block| {
                start(handle, buf, block)
            })
        };
        let path = || self.info.path.clone();
        ended.map_err(|stalled| match stalled {
            Stalled::Os(source) => HidError::Io {
                operation,
                path: path(),
                source,
            },
            Stalled::TimedOut => HidError::TimedOut {
                operation,
                path: path(),
            },
            Stalled::Abandoned => HidError::Abandoned { path: path() },
        })
    }

    /// Fills the slot's buffer with `report` zero-padded to `max` bytes; returns its length.
    ///
    /// # Errors
    ///
    /// [`HidError::NoReport`] or [`HidError::TooLong`] when it does not fit,
    /// [`HidError::Abandoned`] when the slot was given up.
    fn fill(&mut self, report: &[u8], kind: ReportKind, max: usize) -> Result<usize, HidError> {
        let path = &self.info.path;
        let buf = self
            .io
            .buf()
            .ok_or_else(|| HidError::Abandoned { path: path.clone() })?;
        pad_report(report, kind, max, buf)?;
        Ok(buf.len())
    }

    /// Sends `report` (report id first) as a report of `kind`, zero-padded to the device's
    /// length.
    ///
    /// An output report goes with `WriteFile`, a feature report with
    /// `IOCTL_HID_SET_FEATURE`, each waited on for at most [`TRANSFER_WAIT`].
    ///
    /// # Errors
    ///
    /// [`HidError::NoReport`] or [`HidError::TooLong`] when the report does not fit the
    /// device, [`HidError::Io`], [`HidError::ShortWrite`], [`HidError::TimedOut`] or
    /// [`HidError::Abandoned`] when the transfer fails.
    pub fn write(&mut self, kind: ReportKind, report: &[u8]) -> Result<(), HidError> {
        let len = self.fill(report, kind, self.info.lengths.of(kind))?;
        let os = os_len(len, Operation::SetFeature, &self.info.path)?;
        let written = match kind {
            ReportKind::Output => {
                let start = |handle, buf: &mut Vec<u8>, block| {
                    // SAFETY: `buf` and `block` live in the slot until the transfer ends.
                    unsafe { WriteFile(handle, Some(buf), None, Some(block)) }
                };
                // SAFETY: `start` begins one write on the handle it is given.
                unsafe { self.transfer(Operation::WriteOutput, start) }?
            }
            ReportKind::Feature => {
                let start = |handle, buf: &mut Vec<u8>, block| {
                    let input = Some(buf.as_ptr().cast::<c_void>());
                    // SAFETY: `buf` is readable for `os` bytes and, with `block`, lives in the slot until the transfer ends.
                    unsafe {
                        DeviceIoControl(
                            handle,
                            IOCTL_HID_SET_FEATURE,
                            input,
                            os,
                            None,
                            0,
                            None,
                            Some(block),
                        )
                    }
                };
                // SAFETY: `start` begins one feature write on the handle it is given.
                unsafe { self.transfer(Operation::SetFeature, start) }?;
                os
            }
        };
        let written = usize::try_from(written).unwrap_or_default();
        if written != len {
            return Err(HidError::ShortWrite { written, len });
        }
        Ok(())
    }

    /// Reads the feature report with id `id`, report id first, at the device's feature length.
    ///
    /// It goes with `IOCTL_HID_GET_FEATURE`, waited on for at most [`TRANSFER_WAIT`].
    ///
    /// # Errors
    ///
    /// [`HidError::NoReport`] when the device has no feature reports, [`HidError::Io`],
    /// [`HidError::TimedOut`] or [`HidError::Abandoned`] when the transfer fails.
    pub fn read_feature(&mut self, id: ReportId) -> Result<Vec<u8>, HidError> {
        let len = self.fill(&[id.0], ReportKind::Feature, self.info.lengths.feature)?;
        let os = os_len(len, Operation::GetFeature, &self.info.path)?;
        let start = |handle, buf: &mut Vec<u8>, block| {
            let at = buf.as_mut_ptr().cast::<c_void>();
            // SAFETY: `buf` is readable and writable for `os` bytes and, with `block`, lives in the slot until the transfer ends.
            unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_HID_GET_FEATURE,
                    Some(at.cast_const()),
                    os,
                    Some(at),
                    os,
                    None,
                    Some(block),
                )
            }
        };
        // SAFETY: `start` begins one feature read on the handle it is given.
        unsafe { self.transfer(Operation::GetFeature, start) }?;
        let path = &self.info.path;
        let reply = self
            .io
            .buf()
            .ok_or_else(|| HidError::Abandoned { path: path.clone() })?;
        Ok(reply.clone())
    }
}
