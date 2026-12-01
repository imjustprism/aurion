//! Windows GPU backend: display adapters from the config manager, I2C through AMD's `atiadlxx.dll`.
//!
//! ADL signatures, structs and constants are from the ADL SDK headers (MIT,
//! `GPUOpen-LibrariesAndSDKs/display-library`); `docs/protocols/sapphire-nitro-glow-v3.md`
//! names each line.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to the config manager and to AMD's ADL"
)]

use std::ffi::c_void;
use std::io;
use std::ptr;

use aurion_core::{I2cAddress, SmbusByteRead, SmbusByteWrite};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_CLASS, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_BusNumber, DEVPROP_TYPE_INT32, DEVPROP_TYPE_UINT32, DEVPROPTYPE,
};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Memory::{GetProcessHeap, HEAP_NONE, HeapAlloc};
use windows::core::{PCSTR, PCWSTR, s, w};

use crate::gpu::{
    AdapterList, AdlCall, AdlEntry, AdlIndex, DisplayAdapter, GpuError, MatchedCard, PciBus,
    adl_index_for, parse_pci_ids,
};

/// Times the adapter list is re-read when it grows between sizing and reading it.
const LIST_RETRIES: usize = 4;
/// The display adapter setup class, `GUID_DEVCLASS_DISPLAY`, as the config manager filter takes it.
const DISPLAY_CLASS: PCWSTR = w!("{4d36e968-e325-11ce-bfc1-08002be10318}");
/// `ADL_OK` (`adl_defines.h`).
const ADL_OK: i32 = 0;
/// `iEnumConnectedAdapters` = 1: only adapters physically present and enabled (`ADL2_Main_Control_Create` doc).
const ENUM_CONNECTED: i32 = 1;
/// `ADL_DL_I2C_LINE_OEM` (`adl_defines.h`): the line OpenRGB reaches board lighting controllers on.
const LINE_OEM: i32 = 1;
/// `ADL_DL_I2C_ACTIONREAD` (`adl_defines.h`).
const ACTION_READ: i32 = 1;
/// `ADL_DL_I2C_ACTIONWRITE` (`adl_defines.h`).
const ACTION_WRITE: i32 = 2;
/// `ADL_DL_I2C_MAXDATASIZE` (`adl_defines.h`): the most bytes one transfer carries.
const MAX_DATA: usize = 0x18;
/// `ADL_DL_I2C_SPEED_100K` (`adl_defines.h`), in kHz.
const SPEED_KHZ: i32 = 100;
/// The most ADL adapters Aurion reads; one GPU has a few indices, so this is far above any real count.
const MAX_ADL_ADAPTERS: usize = 64;
/// `size_of::<ADLI2C>()` on 64-bit Windows, for `iSize`: seven `int`, padding, one pointer; a test checks it.
const TRANSFER_SIZE: i32 = 40;
/// `ADL_MAX_PATH` (`adl_defines.h`): the length of every string in `AdapterInfo`.
const ADL_MAX_PATH: usize = 256;

/// `ADL_CONTEXT_HANDLE` (`adl_structures.h`): an opaque pointer.
type AdlContext = *mut c_void;
/// `ADL_MAIN_MALLOC_CALLBACK` (`adl_sdk.h`): `void* (__stdcall *)(int)`.
type AllocFn = extern "system" fn(i32) -> *mut c_void;
/// `ADL2_Main_Control_Create(callback, iEnumConnectedAdapters, ADL_CONTEXT_HANDLE*)`.
type CreateFn = unsafe extern "C" fn(AllocFn, i32, *mut AdlContext) -> i32;
/// `ADL2_Main_Control_Destroy(ADL_CONTEXT_HANDLE)`.
type DestroyFn = unsafe extern "C" fn(AdlContext) -> i32;
/// `ADL2_Adapter_NumberOfAdapters_Get(ADL_CONTEXT_HANDLE, int*)`.
type CountFn = unsafe extern "C" fn(AdlContext, *mut i32) -> i32;
/// `ADL2_Adapter_AdapterInfo_Get(ADL_CONTEXT_HANDLE, LPAdapterInfo, int iInputSize)`, size in bytes.
type InfoFn = unsafe extern "C" fn(AdlContext, *mut AdapterInfo, i32) -> i32;
/// `ADL2_Display_WriteAndReadI2C(ADL_CONTEXT_HANDLE, int iAdapterIndex, ADLI2C*)`.
type I2cFn = unsafe extern "C" fn(AdlContext, i32, *mut AdlI2cTransfer) -> i32;
/// What `GetProcAddress` returns for a found export.
type RawFn = unsafe extern "system" fn() -> isize;

/// `ADLI2C` (`adl_structures.h`).
#[repr(C)]
struct AdlI2cTransfer {
    /// `iSize`: size of this struct in bytes.
    size: i32,
    /// `iLine`: which I2C line.
    line: i32,
    /// `iAddress`: the 7-bit address shifted left one bit.
    address: i32,
    /// `iOffset`: the register.
    offset: i32,
    /// `iAction`: read or write.
    action: i32,
    /// `iSpeed`: clock in kHz.
    speed: i32,
    /// `iDataSize`: bytes at `data`.
    data_size: i32,
    /// `pcData`: the bytes sent or received.
    data: *mut u8,
}

/// `AdapterInfo` with its Windows-only members (`adl_structures.h`); strings are NUL-terminated `char` arrays.
#[repr(C)]
struct AdapterInfo {
    /// `iSize`.
    size: i32,
    /// `iAdapterIndex`.
    adapter_index: i32,
    /// `strUDID`.
    udid: [u8; ADL_MAX_PATH],
    /// `iBusNumber`.
    bus_number: i32,
    /// `iDeviceNumber`.
    device_number: i32,
    /// `iFunctionNumber`.
    function_number: i32,
    /// `iVendorID`.
    vendor_id: i32,
    /// `strAdapterName`.
    adapter_name: [u8; ADL_MAX_PATH],
    /// `strDisplayName`.
    display_name: [u8; ADL_MAX_PATH],
    /// `iPresent`.
    present: i32,
    /// `iExist`.
    exist: i32,
    /// `strDriverPath`.
    driver_path: [u8; ADL_MAX_PATH],
    /// `strDriverPathExt`.
    driver_path_ext: [u8; ADL_MAX_PATH],
    /// `strPNPString`.
    pnp_string: [u8; ADL_MAX_PATH],
    /// `iOSDisplayIndex`.
    os_display_index: i32,
}

impl AdapterInfo {
    /// Returns an all-zero entry, as the ADL samples hand to `ADL2_Adapter_AdapterInfo_Get`.
    const fn zeroed() -> Self {
        Self {
            size: 0,
            adapter_index: 0,
            udid: [0; ADL_MAX_PATH],
            bus_number: 0,
            device_number: 0,
            function_number: 0,
            vendor_id: 0,
            adapter_name: [0; ADL_MAX_PATH],
            display_name: [0; ADL_MAX_PATH],
            present: 0,
            exist: 0,
            driver_path: [0; ADL_MAX_PATH],
            driver_path_ext: [0; ADL_MAX_PATH],
            pnp_string: [0; ADL_MAX_PATH],
            os_display_index: 0,
        }
    }

    /// Returns the entry reduced to its index, bus and the ids in its PNP string.
    fn entry(&self) -> AdlEntry {
        let text = self
            .pnp_string
            .split(|&c| c == 0)
            .next()
            .unwrap_or_default();
        AdlEntry {
            index: AdlIndex(self.adapter_index),
            bus: self.bus_number,
            ids: parse_pci_ids(&String::from_utf8_lossy(text)),
        }
    }
}

/// Allocates `size` bytes from the process heap for ADL, or returns null.
///
/// ADL uses this only for buffers it hands back to the caller, and Aurion
/// calls no function that returns one, so nothing allocated here is expected;
/// anything that is would stay allocated until the process ends.
extern "system" fn adl_alloc(size: i32) -> *mut c_void {
    let Ok(bytes) = usize::try_from(size) else {
        return ptr::null_mut();
    };
    // SAFETY: GetProcessHeap takes no arguments and returns the calling process's heap.
    let Ok(heap) = (unsafe { GetProcessHeap() }) else {
        return ptr::null_mut();
    };
    // SAFETY: `heap` is the live process heap; HeapAlloc returns null on failure.
    unsafe { HeapAlloc(heap, HEAP_NONE, bytes) }
}

/// Lists the instance ids of every present display-class device.
///
/// # Errors
///
/// [`GpuError::List`] when the config manager fails, or the list keeps growing past [`LIST_RETRIES`] reads.
fn display_instance_ids() -> Result<Vec<String>, GpuError> {
    let flags = CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT;
    for _ in 0..LIST_RETRIES {
        let mut len = 0_u32;
        // SAFETY: `len` outlives the call and the filter is a NUL-terminated static string.
        let sized = unsafe { CM_Get_Device_ID_List_SizeW(&raw mut len, DISPLAY_CLASS, flags) };
        if sized != CR_SUCCESS {
            return Err(GpuError::List { code: sized.0 });
        }
        let units = usize::try_from(len).map_err(|_| GpuError::List { code: sized.0 })?;
        let mut list = vec![0_u16; units];
        // SAFETY: `list` is writable for its whole length, which the call is told through the slice.
        let listed = unsafe { CM_Get_Device_ID_ListW(DISPLAY_CLASS, &mut list, flags) };
        if listed == CR_BUFFER_SMALL {
            continue;
        }
        if listed != CR_SUCCESS {
            return Err(GpuError::List { code: listed.0 });
        }
        return Ok(list
            .split(|&c| c == 0)
            .filter(|id| !id.is_empty())
            .map(String::from_utf16_lossy)
            .collect());
    }
    Err(GpuError::List {
        code: CR_BUFFER_SMALL.0,
    })
}

/// Reads `DEVPKEY_Device_BusNumber` of the device with instance id `id`.
///
/// # Errors
///
/// [`GpuError::BusNumber`] when the device or property is not found,
/// [`GpuError::BusNumberShape`] when the value is not one non-negative 32-bit integer.
fn bus_number(id: &str) -> Result<PciBus, GpuError> {
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    let mut node = 0_u32;
    // SAFETY: `wide` is NUL-terminated UTF-16 and `node` a writable u32, both outliving the call.
    let located = unsafe {
        CM_Locate_DevNodeW(
            &raw mut node,
            PCWSTR(wide.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        )
    };
    if located != CR_SUCCESS {
        return Err(GpuError::BusNumber { code: located.0 });
    }
    let key = DEVPKEY_Device_BusNumber;
    let mut kind = DEVPROPTYPE::default();
    let mut value = [0_u8; 4];
    let mut size = 4_u32;
    // SAFETY: `value` is writable for `size` bytes; the key, type and size slots outlive the call.
    let read = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            &raw const key,
            &raw mut kind,
            Some(value.as_mut_ptr()),
            &raw mut size,
            0,
        )
    };
    if read != CR_SUCCESS {
        return Err(GpuError::BusNumber { code: read.0 });
    }
    let shape = GpuError::BusNumberShape { kind: kind.0, size };
    if size != 4 {
        return Err(shape);
    }
    let bus = if kind == DEVPROP_TYPE_UINT32 {
        u32::from_le_bytes(value)
    } else if kind == DEVPROP_TYPE_INT32 {
        u32::try_from(i32::from_le_bytes(value)).map_err(|_| shape)?
    } else {
        return Err(shape);
    };
    Ok(PciBus(bus))
}

/// Lists every present PCI display adapter with its ids and bus.
///
/// # Errors
///
/// [`GpuError::List`] when the OS cannot list display adapters. A
/// display-class device that is not PCI or whose bus cannot be read is
/// returned in [`AdapterList::refused`], not as an error.
pub fn display_adapters() -> Result<AdapterList, GpuError> {
    let mut found = AdapterList::default();
    for instance_id in display_instance_ids()? {
        let read = parse_pci_ids(&instance_id)
            .map_err(GpuError::from)
            .and_then(|ids| Ok((ids, bus_number(&instance_id)?)));
        match read {
            Ok((ids, bus)) => found.adapters.push(DisplayAdapter {
                instance_id,
                ids,
                bus,
            }),
            Err(error) => found.refused.push((instance_id, error)),
        }
    }
    Ok(found)
}

/// Returns `Ok` when an ADL call returned `ADL_OK`.
///
/// # Errors
///
/// [`GpuError::Adl`] naming `call` and its status otherwise.
const fn adl_ok(call: AdlCall, status: i32) -> Result<(), GpuError> {
    if status == ADL_OK {
        Ok(())
    } else {
        Err(GpuError::Adl { call, status })
    }
}

/// `atiadlxx.dll`, loaded from `System32` and freed on drop.
struct Library(HMODULE);

impl Library {
    /// Loads `atiadlxx.dll` from `System32` only, so no other directory can plant one.
    ///
    /// # Errors
    ///
    /// [`GpuError::Library`] when it is not installed or will not load.
    fn load() -> Result<Self, GpuError> {
        // SAFETY: the name is a NUL-terminated static string; the flags only restrict the search path.
        let module =
            unsafe { LoadLibraryExW(w!("atiadlxx.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        module
            .map(Self)
            .map_err(|e| GpuError::Library(io::Error::from(e)))
    }

    /// Returns the export `name`.
    ///
    /// # Errors
    ///
    /// [`GpuError::MissingExport`] when the library has none.
    fn export(&self, name: PCSTR, label: &'static str) -> Result<RawFn, GpuError> {
        // SAFETY: the module is loaded for as long as `self` lives and `name` is a NUL-terminated static string.
        unsafe { GetProcAddress(self.0, name) }.ok_or(GpuError::MissingExport(label))
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: the module came from LoadLibraryExW and is freed once, here, after every ADL call has returned.
        let freed = unsafe { FreeLibrary(self.0) };
        debug_assert!(freed.is_ok(), "FreeLibrary refused atiadlxx.dll");
    }
}

/// The ADL functions Aurion calls.
struct AdlApi {
    /// `ADL2_Main_Control_Create`.
    create: CreateFn,
    /// `ADL2_Main_Control_Destroy`.
    destroy: DestroyFn,
    /// `ADL2_Adapter_NumberOfAdapters_Get`.
    count: CountFn,
    /// `ADL2_Adapter_AdapterInfo_Get`.
    info: InfoFn,
    /// `ADL2_Display_WriteAndReadI2C`.
    i2c: I2cFn,
}

impl AdlApi {
    /// Looks up every function in `library`.
    ///
    /// # Errors
    ///
    /// [`GpuError::MissingExport`] naming the first one missing.
    fn load(library: &Library) -> Result<Self, GpuError> {
        let create = library.export(s!("ADL2_Main_Control_Create"), "ADL2_Main_Control_Create")?;
        let destroy =
            library.export(s!("ADL2_Main_Control_Destroy"), "ADL2_Main_Control_Destroy")?;
        let count = library.export(
            s!("ADL2_Adapter_NumberOfAdapters_Get"),
            "ADL2_Adapter_NumberOfAdapters_Get",
        )?;
        let info = library.export(
            s!("ADL2_Adapter_AdapterInfo_Get"),
            "ADL2_Adapter_AdapterInfo_Get",
        )?;
        let i2c = library.export(
            s!("ADL2_Display_WriteAndReadI2C"),
            "ADL2_Display_WriteAndReadI2C",
        )?;
        Ok(Self {
            // SAFETY: the export is ADL2_Main_Control_Create, whose signature `adl.h` declares as CreateFn.
            create: unsafe { std::mem::transmute::<RawFn, CreateFn>(create) },
            // SAFETY: the export is ADL2_Main_Control_Destroy, whose signature `adl.h` declares as DestroyFn.
            destroy: unsafe { std::mem::transmute::<RawFn, DestroyFn>(destroy) },
            // SAFETY: the export is ADL2_Adapter_NumberOfAdapters_Get, declared in `adapter.h` as CountFn.
            count: unsafe { std::mem::transmute::<RawFn, CountFn>(count) },
            // SAFETY: the export is ADL2_Adapter_AdapterInfo_Get, declared in `adapter.h` as InfoFn.
            info: unsafe { std::mem::transmute::<RawFn, InfoFn>(info) },
            // SAFETY: the export is ADL2_Display_WriteAndReadI2C, declared in `display.h` as I2cFn.
            i2c: unsafe { std::mem::transmute::<RawFn, I2cFn>(i2c) },
        })
    }
}

/// An ADL2 context, destroyed on drop before its library is freed.
struct Session {
    /// The context `ADL2_Main_Control_Create` returned; valid until drop.
    context: AdlContext,
    /// The functions, valid while `library` is loaded.
    api: AdlApi,
    /// The library; declared last so it is freed after the context is destroyed.
    _library: Library,
}

impl Session {
    /// Loads ADL and creates a context over the adapters that are present and enabled.
    ///
    /// # Errors
    ///
    /// [`GpuError::Library`], [`GpuError::MissingExport`] or [`GpuError::Adl`] from `ADL2_Main_Control_Create`.
    fn open() -> Result<Self, GpuError> {
        let library = Library::load()?;
        let api = AdlApi::load(&library)?;
        let mut context: AdlContext = ptr::null_mut();
        // SAFETY: `create` is ADL2_Main_Control_Create from the loaded library; `context` is a writable slot.
        let status = unsafe { (api.create)(adl_alloc, ENUM_CONNECTED, &raw mut context) };
        adl_ok(AdlCall::Create, status)?;
        Ok(Self {
            context,
            api,
            _library: library,
        })
    }

    /// Returns every adapter ADL lists, reduced to index, bus and PNP ids.
    ///
    /// # Errors
    ///
    /// [`GpuError::Adl`] when a call fails, [`GpuError::AdapterCount`] when the count is out of range.
    fn entries(&self) -> Result<Vec<AdlEntry>, GpuError> {
        let mut count = 0_i32;
        // SAFETY: `self.api.count` is ADL2_Adapter_NumberOfAdapters_Get on a live context; `count` is a writable int.
        let counted = unsafe { (self.api.count)(self.context, &raw mut count) };
        adl_ok(AdlCall::CountAdapters, counted)?;
        let out_of_range = GpuError::AdapterCount {
            count,
            max: MAX_ADL_ADAPTERS,
        };
        let n = usize::try_from(count)
            .ok()
            .filter(|n| (1..=MAX_ADL_ADAPTERS).contains(n))
            .ok_or(out_of_range)?;
        let mut infos: Vec<AdapterInfo> = (0..n).map(|_| AdapterInfo::zeroed()).collect();
        let bytes = n
            .checked_mul(size_of::<AdapterInfo>())
            .and_then(|b| i32::try_from(b).ok())
            .ok_or(GpuError::AdapterCount {
                count,
                max: MAX_ADL_ADAPTERS,
            })?;
        // SAFETY: `infos` holds `n` writable AdapterInfo entries, `bytes` bytes in all, as `iInputSize` says.
        let listed = unsafe { (self.api.info)(self.context, infos.as_mut_ptr(), bytes) };
        adl_ok(AdlCall::AdapterInfo, listed)?;
        Ok(infos.iter().map(AdapterInfo::entry).collect())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the context came from ADL2_Main_Control_Create and is destroyed once, here, while the library is loaded.
        let status = unsafe { (self.api.destroy)(self.context) };
        debug_assert_eq!(status, ADL_OK, "ADL2_Main_Control_Destroy failed");
    }
}

/// The OEM I2C line of one matched AMD GPU, through ADL, talking to one fixed address.
///
/// Holds a raw ADL context, so it is neither `Send` nor `Sync`: ADL2 does not
/// serialise calls, and one owner calling through `&mut self` does. It has no
/// pacing of its own: [`crate::link::Paced`] holds every read and write to the
/// driver's gap.
pub struct AdlI2c {
    /// The ADL context and functions.
    session: Session,
    /// The ADL index of the GPU.
    index: AdlIndex,
    /// The one address every transfer goes to.
    address: I2cAddress,
}

impl std::fmt::Debug for AdlI2c {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdlI2c")
            .field("index", &self.index)
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl AdlI2c {
    /// Opens ADL and finds the adapter for `card`, for transfers to `address` only; sends
    /// nothing on any bus.
    ///
    /// The ADL adapter used is the lowest index on the card's bus whose PNP
    /// string carries the card's four ids.
    ///
    /// # Errors
    ///
    /// [`GpuError::Address`] when `address` does not fit 7 bits,
    /// [`GpuError::Library`], [`GpuError::MissingExport`] or [`GpuError::Adl`]
    /// when ADL will not open or list adapters, [`GpuError::NotInAdl`] when no
    /// ADL adapter matches.
    pub fn open(card: &MatchedCard, address: I2cAddress) -> Result<Self, GpuError> {
        wire_address(address)?;
        let adapter = card.adapter();
        let session = Session::open()?;
        let index = adl_index_for(&session.entries()?, adapter).ok_or(GpuError::NotInAdl {
            ids: adapter.ids,
            bus: adapter.bus,
        })?;
        Ok(Self {
            session,
            index,
            address,
        })
    }

    /// Returns the ADL index of the GPU.
    #[must_use]
    pub const fn index(&self) -> AdlIndex {
        self.index
    }

    /// Checks that a transfer goes to the address fixed at open.
    ///
    /// # Errors
    ///
    /// [`GpuError::OtherAddress`] when it does not.
    fn ours(&self, address: I2cAddress) -> Result<(), GpuError> {
        if address == self.address {
            Ok(())
        } else {
            Err(GpuError::OtherAddress {
                fixed: self.address,
                asked: address,
            })
        }
    }

    /// Reads one byte with an SMBus read-byte-data transfer on the OEM line, once.
    ///
    /// The register goes in `iOffset` and one byte comes back, the mapping
    /// OpenRGB's ADL backend uses for a read-byte-data.
    ///
    /// # Errors
    ///
    /// [`GpuError::OtherAddress`] for another address than the one fixed at
    /// open, [`GpuError::Adl`] when ADL reports a failure.
    pub fn read_byte(&mut self, request: SmbusByteRead) -> Result<u8, GpuError> {
        self.ours(request.address)?;
        let mut byte = [0_u8];
        let offset = i32::from(request.register.0);
        self.transfer(offset, ACTION_READ, &mut byte)?;
        let [value] = byte;
        Ok(value)
    }

    /// Writes one byte with an SMBus write-byte-data transfer on the OEM line, once.
    ///
    /// `iOffset` is 0 and the data is the register then the value, the mapping
    /// OpenRGB's ADL backend uses for a write-byte-data.
    ///
    /// # Errors
    ///
    /// [`GpuError::OtherAddress`] for another address than the one fixed at
    /// open, [`GpuError::Adl`] when ADL reports a failure.
    pub fn write_byte(&mut self, request: SmbusByteWrite) -> Result<(), GpuError> {
        self.ours(request.address)?;
        let mut data = [request.register.0, request.value];
        self.transfer(0, ACTION_WRITE, &mut data)
    }

    /// Makes one `ADL2_Display_WriteAndReadI2C` call on the OEM line to the fixed address.
    ///
    /// # Errors
    ///
    /// [`GpuError::DataSize`] when `data` is empty or longer than ADL takes,
    /// [`GpuError::Adl`] when ADL reports a failure.
    fn transfer(&mut self, offset: i32, action: i32, data: &mut [u8]) -> Result<(), GpuError> {
        let data_size = data_size(data.len())?;
        let mut transfer = AdlI2cTransfer {
            size: TRANSFER_SIZE,
            line: LINE_OEM,
            address: wire_address(self.address)?,
            offset,
            action,
            speed: SPEED_KHZ,
            data_size,
            data: data.as_mut_ptr(),
        };
        // SAFETY: `i2c` is ADL2_Display_WriteAndReadI2C on a live context; `transfer` and the `data_size` bytes it points at outlive the call.
        let status = unsafe {
            (self.session.api.i2c)(self.session.context, self.index.0, &raw mut transfer)
        };
        adl_ok(AdlCall::WriteAndReadI2c, status)
    }
}

/// Returns `len` as `iDataSize` when ADL takes that many bytes in one transfer.
///
/// # Errors
///
/// [`GpuError::DataSize`] when `len` is 0 or over [`MAX_DATA`].
fn data_size(len: usize) -> Result<i32, GpuError> {
    let refused = GpuError::DataSize { len, max: MAX_DATA };
    if !(1..=MAX_DATA).contains(&len) {
        return Err(refused);
    }
    i32::try_from(len).map_err(|_| refused)
}

/// Returns `address` shifted left one bit, as `iAddress` takes it.
///
/// # Errors
///
/// [`GpuError::Address`] when `address` does not fit 7 bits.
fn wire_address(address: I2cAddress) -> Result<i32, GpuError> {
    (address.0 < 0x80)
        .then(|| i32::from(address.0) << 1)
        .ok_or(GpuError::Address(address))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Devices::DeviceAndDriverInstallation::GUID_DEVCLASS_DISPLAY;

    /// Checks that the class filter string is `GUID_DEVCLASS_DISPLAY`.
    ///
    /// # Panics
    ///
    /// When it differs.
    #[test]
    fn display_class_filter_is_the_display_guid() {
        // SAFETY: DISPLAY_CLASS is a NUL-terminated static string.
        let text = unsafe { DISPLAY_CLASS.to_string() }.unwrap();
        let expected = format!("{{{GUID_DEVCLASS_DISPLAY:?}}}").to_ascii_lowercase();
        assert_eq!(text, expected);
    }

    /// Checks the struct sizes against the ADL headers on 64-bit Windows.
    ///
    /// # Panics
    ///
    /// When a layout differs.
    #[test]
    fn adl_structs_have_header_sizes() {
        assert_eq!(
            size_of::<AdlI2cTransfer>(),
            usize::try_from(TRANSFER_SIZE).unwrap()
        );
        assert_eq!(size_of::<AdlI2cTransfer>(), 40);
        assert_eq!(
            size_of::<AdapterInfo>(),
            4 * 2 + 256 + 4 * 4 + 256 * 2 + 4 * 2 + 256 * 3 + 4
        );
    }

    /// Checks that payloads of 1 to 24 bytes pass and others are refused.
    ///
    /// # Panics
    ///
    /// When a result differs.
    #[test]
    fn payload_sizes_are_bounded() {
        assert_eq!(data_size(1).unwrap(), 1);
        assert_eq!(data_size(2).unwrap(), 2);
        assert_eq!(data_size(24).unwrap(), 24);
        assert!(matches!(
            data_size(0),
            Err(GpuError::DataSize { len: 0, max: 24 })
        ));
        assert!(matches!(
            data_size(25),
            Err(GpuError::DataSize { len: 25, max: 24 })
        ));
    }

    /// Checks that addresses shift left and 8-bit ones are refused.
    ///
    /// # Panics
    ///
    /// When a result differs.
    #[test]
    fn addresses_shift_and_8_bit_ones_are_refused() {
        assert_eq!(wire_address(I2cAddress(0x28)).unwrap(), 0x50);
        assert_eq!(wire_address(I2cAddress(0x7F)).unwrap(), 0xFE);
        assert!(matches!(
            wire_address(I2cAddress(0x80)),
            Err(GpuError::Address(I2cAddress(0x80)))
        ));
    }
}
