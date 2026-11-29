//! Windows HID backend: config manager enumeration and `hid.dll` transfers.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to the Windows HID API"
)]

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use aurion_core::{ProductId, ReportId, ReportKind, Usage, UsagePage, VendorId};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetAttributes,
    HidD_GetFeature, HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetProductString,
    HidD_SetFeature, HidP_GetCaps, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    WriteFile,
};
use windows::core::{GUID, PCWSTR};

use crate::{Enumeration, HidError, HidInfo, HidPath, Operation, ReportLengths, pad_report};

/// Times the interface list is re-read when it grows between sizing and reading it.
const LIST_RETRIES: usize = 4;
/// UTF-16 units in a product string buffer: the 126 characters USB allows, plus NUL.
const PRODUCT_UNITS: usize = 127;

/// How an interface is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    /// No read or write access: enough for attributes and capabilities, and allowed on keyboards and mice.
    Query,
    /// Read and write access, for transfers.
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
    let rights = match access {
        Access::Query => 0,
        Access::ReadWrite => GENERIC_READ.0 | GENERIC_WRITE.0,
    };
    // SAFETY: the path is NUL-terminated UTF-16 that outlives the call.
    let opened = unsafe {
        CreateFileW(
            PCWSTR(path.as_wide().as_ptr()),
            rights,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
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

/// An open HID interface that reports can be written to and read from.
#[derive(Debug)]
pub struct HidDevice {
    /// The interface's handle, opened for reading and writing.
    handle: OwnedHandle,
    /// What enumeration reported about the interface.
    info: HidInfo,
    /// Scratch space for padded reports, reused across writes.
    buf: Vec<u8>,
}

impl HidDevice {
    /// Opens the interface `info` describes for reading and writing.
    ///
    /// # Errors
    ///
    /// [`HidError::Io`] when the OS refuses to open it, for example because another program holds it exclusively.
    pub fn open(info: HidInfo) -> Result<Self, HidError> {
        let handle = open(&info.path, Access::ReadWrite)?;
        let capacity = info.lengths.output.max(info.lengths.feature);
        Ok(Self {
            handle,
            info,
            buf: Vec::with_capacity(capacity),
        })
    }

    /// Returns what enumeration reported about the interface.
    #[must_use]
    pub const fn info(&self) -> &HidInfo {
        &self.info
    }

    /// Sends `report` (report id first) as a report of `kind`, zero-padded to the device's length.
    ///
    /// # Errors
    ///
    /// [`HidError::NoReport`] or [`HidError::TooLong`] when the report does not
    /// fit the device, [`HidError::Io`] or [`HidError::ShortWrite`] when the OS call fails.
    pub fn write(&mut self, kind: ReportKind, report: &[u8]) -> Result<(), HidError> {
        pad_report(report, kind, self.info.lengths.of(kind), &mut self.buf)?;
        let path = &self.info.path;
        match kind {
            ReportKind::Output => {
                let mut written = 0_u32;
                // SAFETY: the buffer and the written count outlive this synchronous call.
                let result = unsafe {
                    WriteFile(
                        raw(&self.handle),
                        Some(&self.buf),
                        Some(&raw mut written),
                        None,
                    )
                };
                result.map_err(|e| HidError::Io {
                    operation: Operation::WriteOutput,
                    path: path.clone(),
                    source: e.into(),
                })?;
                let written = usize::try_from(written).unwrap_or_default();
                if written != self.buf.len() {
                    return Err(HidError::ShortWrite {
                        written,
                        len: self.buf.len(),
                    });
                }
            }
            ReportKind::Feature => {
                let len = os_len(self.buf.len(), Operation::SetFeature, path)?;
                // SAFETY: the buffer is readable for `len` bytes.
                if !unsafe {
                    HidD_SetFeature(raw(&self.handle), self.buf.as_ptr().cast::<c_void>(), len)
                } {
                    return Err(last_error(Operation::SetFeature, path));
                }
            }
        }
        Ok(())
    }

    /// Reads the feature report with id `id`, report id first, at the device's feature length.
    ///
    /// # Errors
    ///
    /// [`HidError::NoReport`] when the device has no feature reports, [`HidError::Io`] when the OS call fails.
    pub fn read_feature(&mut self, id: ReportId) -> Result<Vec<u8>, HidError> {
        let max = self.info.lengths.feature;
        let mut reply = Vec::with_capacity(max);
        pad_report(&[id.0], ReportKind::Feature, max, &mut reply)?;
        let len = os_len(reply.len(), Operation::GetFeature, &self.info.path)?;
        // SAFETY: `reply` is writable for `len` bytes and starts with the report id.
        if !unsafe { HidD_GetFeature(raw(&self.handle), reply.as_mut_ptr().cast::<c_void>(), len) }
        {
            return Err(last_error(Operation::GetFeature, &self.info.path));
        }
        Ok(reply)
    }
}
