# Sapphire Nitro Glow V3 (NITRO+ RX 9070 XT, 1002:7550 1DA2:E489)

Clean-room reference: facts only, written fresh. Drivers are written from this file. Nothing here has been sent to the owner's card yet; every bus fact below is from the sources named, not from a capture.

## Sources

| Tag | Source | Licence | Used for |
|---|---|---|---|
| ADL | AMD Display Library SDK, `GPUOpen-LibrariesAndSDKs/display-library`, commit `84c881cb`: `include/adl_structures.h`, `include/adl_defines.h`, `include/adl_sdk.h`, `Public-Documents/html/group__ADAPTERMAINAPI.html`, `group__I2CDDCEDIDAPI.html`, `adl_8h.html`, `Sample/Adl2/Adl2_Sample.cpp`, `Sample/OverdriveN/OverdriveN.cpp` | MIT | ADL structs, constants, function signatures, library name |
| ORGB | OpenRGB, `gitlab.com/CalcProgrammer1/OpenRGB`, commit `9c8911c6` (2026-11-27) | GPL-2.0-or-later, facts only, no code copied | register numbers, mode values, address, id table entry, the SMBus-to-ADL mapping |
| MS | Microsoft Learn: "Identifiers for PCI Devices", `CM_Get_Device_ID_ListW`, `DEVPKEY_Device_BusNumber` | documentation | PCI hardware id format, display adapter lookup |
| Owner | Device Manager on the owner's machine | own | `PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0` |

## Ids

| Field | Value | Source |
|---|---|---|
| PCI vendor | 0x1002 (AMD) | Owner; ORGB `pci_ids/pci_ids.h` ~14 `AMD_GPU_VEN` |
| PCI device | 0x7550 (Navi 48) | Owner; ORGB `pci_ids.h` ~46 `AMD_NAVI48_DEV` |
| Subsystem vendor | 0x1DA2 (Sapphire) | Owner; ORGB `pci_ids.h` ~178 `SAPPHIRE_SUB_VEN` |
| Subsystem device | 0xE489 (NITRO+ RX 9070 XT) | Owner; ORGB `pci_ids.h` ~1031 `SAPPHIRE_NAVI48_NITRO_PLUS_SUB_DEV`, detector `SapphireGPUControllerDetect.cpp` ~99 |

Windows reports a PCI hardware id as `PCI\VEN_v(4)&DEV_d(4)&SUBSYS_s(4)n(4)&REV_r(2)`, where `s(4)` is the subsystem id and `n(4)` the subsystem vendor id (MS "Identifiers for PCI Devices"). So `SUBSYS_E4891DA2` is subsystem device 0xE489, subsystem vendor 0x1DA2.

ORGB also lists a second 9070 XT NITRO+ subsystem (`SAPPHIRE_NAVI48_NITRO_PLUS_SUB_DEV2`, ~100). Aurion's table holds only the owner's 0xE489 until another card is seen.

## Bus path (Windows)

- Library: `atiadlxx.dll`, installed by the AMD driver in `System32` (ADL `Adl2_Sample.cpp` ~90 loads it by name; present on the owner's machine). Aurion loads it with `LOAD_LIBRARY_SEARCH_SYSTEM32` only.
- Calls, all returning `int` with `ADL_OK` = 0 (ADL `adl_defines.h` ~109), declared without a calling convention, so the platform C convention (ADL `adl.h`, `adapter.h`, `display.h` sources):
  - `ADL2_Main_Control_Create(ADL_MAIN_MALLOC_CALLBACK callback, int iEnumConnectedAdapters, ADL_CONTEXT_HANDLE *context)`; `iEnumConnectedAdapters` = 1 lists only adapters physically present and enabled. The callback (`typedef void* (__stdcall *)(int)`, `adl_sdk.h` ~37) allocates output buffers for functions that return them; Aurion calls none of those.
  - `ADL2_Adapter_NumberOfAdapters_Get(ADL_CONTEXT_HANDLE, int *lpNumAdapters)`.
  - `ADL2_Adapter_AdapterInfo_Get(ADL_CONTEXT_HANDLE, LPAdapterInfo lpInfo, int iInputSize)`, `iInputSize` = buffer size in bytes (`OverdriveN.cpp` ~1824 passes `sizeof(AdapterInfo) * n`).
  - `ADL2_Display_WriteAndReadI2C(ADL_CONTEXT_HANDLE, int iAdapterIndex, ADLI2C *plI2C)`.
  - `ADL2_Main_Control_Destroy(ADL_CONTEXT_HANDLE)`.
  - ADL2 does not serialise calls between threads; the client must (`adl_8h.html`, `ADL2_Main_Control_Create`).
- `ADLI2C` (`adl_structures.h` ~742-760), seven `int` then `char *`: `iSize`, `iLine`, `iAddress` (7-bit address shifted left one bit), `iOffset`, `iAction`, `iSpeed` (kHz), `iDataSize`, `pcData`.
- Constants (`adl_defines.h`): `ADL_DL_I2C_LINE_OEM` 1 (~971), `ADL_DL_I2C_ACTIONREAD` 1, `ADL_DL_I2C_ACTIONWRITE` 2 (~88-89), `ADL_DL_I2C_SPEED_100K` 100 (~988), `ADL_DL_I2C_MAXDATASIZE` 0x18 (~981), `ADL_MAX_PATH` 256 (~53).
- `AdapterInfo` on Windows (`adl_structures.h` ~42-83): `iSize`, `iAdapterIndex`, `strUDID[256]`, `iBusNumber`, `iDeviceNumber`, `iFunctionNumber`, `iVendorID`, `strAdapterName[256]`, `strDisplayName[256]`, `iPresent`, `iExist`, `strDriverPath[256]`, `strDriverPathExt[256]`, `strPNPString[256]`, `iOSDisplayIndex`.
- Adapter match: Windows lists present display-class devices (`CM_Get_Device_ID_ListW` with `CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT` and the display class GUID `{4d36e968-e325-11ce-bfc1-08002be10318}`), Aurion parses each instance id's PCI ids and reads `DEVPKEY_Device_BusNumber` (MS). The ADL adapter used is the lowest `iAdapterIndex` whose `iBusNumber` equals that bus and whose `strPNPString` carries the same four ids (ORGB `i2c_smbus_amdadl.cpp` ~99-127 reads the ids from `strPNPString` the same way). One GPU can have several ADL indices (`AdapterInfo` doc on `iAdapterIndex`).

### SMBus byte-data read over ADL (ORGB `i2c_smbus_amdadl.cpp` ~146-197)

| Field | Value |
|---|---|
| `iSize` | `sizeof(ADLI2C)` |
| `iLine` | 1, `ADL_DL_I2C_LINE_OEM` |
| `iAddress` | 0x28 << 1 = 0x50 |
| `iOffset` | the register |
| `iAction` | 1, read |
| `iSpeed` | 100 |
| `iDataSize` | 1 |
| `pcData` | one byte, filled by the driver |

### SMBus byte-data write over ADL (ORGB `i2c_smbus_amdadl.cpp` ~199-210)

Same as the read except `iAction` = 2 (`ADL_DL_I2C_ACTIONWRITE`), `iOffset` = 0, `iDataSize` = 2 and `pcData` = register, value. ORGB puts the register in the data, not in `iOffset`, for writes.

What ADL puts on the wire for either (address+W, offset, repeated start or stop, address+R, one byte) is not documented by ADL; they are the transfers ORGB calls an SMBus read-byte-data and write-byte-data. Unconfirmed on RDNA4. The minimum gap is enforced inside `aurion-hal`'s `AdlI2c` for every transfer, read or write.

## Address and registers

7-bit address 0x28 (ORGB `SapphireGPUControllerDetect.cpp` ~25 `SAPPHIRE_NITRO_GLOW_V3_ADDR`). One byte per register (ORGB `SapphireNitroGlowV3Controller.cpp`, every access is `i2c_smbus_read_byte_data` / `write_byte_data`).

| Register | Name | Read meaning | Source |
|---|---|---|---|
| 0x0F | external control | 0 off; ORGB treats any non-zero as on (`(bool)` cast, `.cpp` ~75) | ORGB `.h` ~22 |
| 0x10 | mode | see the mode table | ORGB `.h` ~21 |
| 0x1A | red | 0..255 | ORGB `.h` ~30 |
| 0x1B | green | 0..255 | ORGB `.h` ~31 |
| 0x1C | blue | 0..255 | ORGB `.h` ~32 |
| 0x3E | brightness | raw byte; scale and range unknown | ORGB `.h` ~23 (name only; ORGB never writes it from its RGB controller) |

Registers 0x11, 0x12, 0x13, 0x15, 0x16 (animation speeds and runway repeat count) and 0x29 (music volume) exist in ORGB's header (~24-29) and are not touched by Aurion.

Mode values (ORGB `.h` ~37-45): 0x00 rainbow, 0x01 runway, 0x02 colour cycle, 0x03 serial, 0x04 Sapphire blue, 0x05 audio visualisation, 0x06 custom (ORGB's "Static"), 0x07 off, 0xFF external control. ORGB never writes 0xFF to the mode register; it selects external control through 0x0F (`RGBController_SapphireNitroGlowV3.cpp` ~237-239) and only reads modes back. Aurion's parser refuses any other mode byte and any external control byte other than 0 or 1.

## Writes

An SMBus write-byte-data of `value` into a register (ORGB `SapphireNitroGlowV3Controller.cpp`, every setter is `i2c_smbus_write_byte_data`).

| Register | Written by Aurion | Values written | Source | Volatile? |
|---|---|---|---|---|
| 0x0F external control | yes | 0x00 (off); 0x01 only when restoring a state read with it on | ORGB `RGBController_SapphireNitroGlowV3.cpp` ~208-245: every mode writes 0 first, "External Control" writes 1 (`SetExternalControl((unsigned char)enabled)`, `.cpp` ~80) | unconfirmed |
| 0x10 mode | yes | 0x00..0x07 from the mode table; never 0xFF | ORGB `RGBController_SapphireNitroGlowV3.cpp` ~208-245 (`SetMode(mode.value)`) | unconfirmed |
| 0x1A, 0x1B, 0x1C colour | yes | 0..255 each | ORGB `.cpp` ~56-61 `SetColor` writes R, G, B in that order | unconfirmed |
| 0x3E brightness | no | - | name only; no source gives its range or scale, so it is never written | - |
| 0x11-0x16, 0x29 | no | - | animation speeds, repeat count, music volume; not needed | - |

Persistence: ORGB marks this device as having no save (`@save :x:` in `RGBController_SapphireNitroGlowV3.cpp` ~18) and sends no save command, and no source names a save or flash register. Whether the controller keeps register writes across a power cycle on its own is **unconfirmed**. Aurion sends no save command because none is documented.

### Static colour (`aurion-drivers` `static_colour`, ORGB "Static" then its colour update)

0x0F <- 0x00, 0x10 <- 0x06 (custom), 0x1A <- R, 0x1B <- G, 0x1C <- B. ORGB's "Static" mode is custom mode with external control off (`RGBController_SapphireNitroGlowV3.cpp` ~35-40, ~208-211); "External Control" (0x0F <- 1) never writes a colour, so it is not the software colour path.

### Hand back to a hardware effect (`release`)

0x0F <- 0x00, then 0x10 <- the effect (rainbow 0x00, runway 0x01, colour cycle 0x02, serial 0x03, Sapphire blue 0x04, off 0x07). ORGB switches every effect this way (~213-245); for "off" it also writes colour 0, 0, 0 first, which Aurion does not. No source names the card's factory default effect, so the caller names one.

### Restore a state read earlier (`restore`)

Colour first (0x1A, 0x1B, 0x1C), then: with external control off, 0x0F <- 0x00 then 0x10 <- the mode read; with it on, 0x10 <- the mode read (unless it read 0xFF, which is never written) then 0x0F <- 0x01. Brightness is not written.

## Never sent

- No presence probe. ORGB's detector (`SapphireGPUControllerDetect.cpp` ~28-37) tests presence with an SMBus read-byte with no register on every AMD GPU bus that matches; OpenRGB issue 4888 (Linux, kernel 6.15, Sapphire 9070 XT Pure and NITRO+) reports a full system freeze when OpenRGB detects the GPU. Aurion never scans, never probes and never reads without a register: it reads only the registers above, at 0x28 only, after the PCI ids match.
- No other address, no other line.

## Timings

No source gives a gap between transfers. Aurion's driver waits `MIN_TRANSFER_GAP` = 5 ms between any two transfers (its own conservative choice, not a measured limit), and `nitro-info` makes one attempt per register, never retrying.

## `aurion-probe nitro-info`

After exactly one present display adapter matches the id table, it sends six SMBus read-byte-data transfers at 0x28, 5 ms apart, in this order: 0x10, 0x0F, 0x1A, 0x1B, 0x1C, 0x3E. It writes nothing.

## `aurion-probe nitro-static R G B`

Refuses unless exactly one present display adapter matches the id table. Then, every transfer once, 5 ms apart, address 0x28 on the OEM line, through the service's own `family::read_card` and `Card` driver:

1. The six `nitro-info` reads (0x10, 0x0F, 0x1A, 0x1B, 0x1C, 0x3E), printed parsed as "before". If they do not parse, nothing is written.
2. Writes: 0x0F <- 0x00, 0x10 <- 0x06, then 0x1A, 0x1B, 0x1C with the colour scaled by the provisional white balance below. Each is one ADL call with `iOffset` 0, `iDataSize` 2, data `register value`. The first failure stops the command.
3. The six reads again, printed as "after".

For white (`255 255 255`) the write data is `0F 00`, `10 06`, `1A 0F`, `1B 19`, `1C FF`. Before 2026-12-01 the probe wrote the colour unscaled (`1A FF`, `1B FF`, `1C FF`); it now proves exactly what the service sends. The "before" print is what restores the card by hand.

## `aurion-probe nitro-release EFFECT`

Same id check and "before" reads; then 0x0F <- 0x00, 0x10 <- the effect (`rainbow` 0x00, `runway` 0x01, `colour-cycle` 0x02, `serial` 0x03, `sapphire-blue` 0x04, `off` 0x07); then the "after" reads.

## Open questions


1. Is ADL's OEM line (1) the line the Nitro Glow controller sits on for RDNA4 on Windows? Only ORGB's general ADL backend says line 1; unconfirmed on this card.
2. Does `ADL2_Display_WriteAndReadI2C` freeze or fail on this card the way the Linux path in issue 4888 did? The first read by the owner answers it.
3. What 0x3E holds: its range and scale. The first read gives one value.
4. Colour order: ORGB writes R to 0x1A, G to 0x1B, B to 0x1C (`.cpp` ~56-61) but reads them back into its colour as (red, blue, green) (`RGBController_SapphireNitroGlowV3.cpp` ~137-141). Which is right is unconfirmed.
5. What external control means on the card. By name and by how ORGB uses it (it never writes a colour in that mode), most likely "follow the motherboard ARGB sync header"; unconfirmed.
6. Whether register writes persist across a power cycle (see Writes).

## Aurion's driver (`aurion-drivers` `Card`)

One unit, the whole card. The first frame sends `static_colour` (0x0F <- 00, 0x10 <- 06, 0x1A, 0x1B, 0x1C); later frames send only 0x1A, 0x1B, 0x1C, as ORGB's colour update does once the mode is set (`SetColor`, `.cpp` ~56-61). Restore sends `restore` of the state read before the first write. 0x3E is never written. Pacing: `MIN_TRANSFER_GAP` 5 ms and `MAX_FRAME_RATE` 10 Hz, both Aurion's own cautious choices, unmeasured.

### White balance (provisional)

Source: the owner's eye test 2026-11-30, one point, provisional. `FF FF FF` looked yellow; `0/0/255` looked dark blue (so the register order R, G, B holds and the blue LED is weak); `150/190/255` and `70/110/255` still looked yellowish; `15/25/255` looked white. So red and green are far brighter than blue, and the response is not linear.

The driver scales each channel by one straight gain before writing it, `WHITE_BALANCE` = red 15/255, green 25/255, blue 255/255, rounded to the nearest step: white `FF FF FF` is written as `0F 19 FF`, and full red `FF 00 00` as `0F 00 00`. One point fixes one gain per channel; it is not a calibration, and colours away from white (pure red or green are written very dim) are not verified by eye.
