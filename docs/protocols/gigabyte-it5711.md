# Gigabyte RGB Fusion 2 USB, ITE IT5711 (048D:5711)

Clean-room reference: facts only, written fresh. Drivers are written from this file.

## Interfaces (measured on the owner's X870E AORUS ELITE WIFI7, 2026-11-29, `aurion-probe list`)

| Usage page:usage | In/out/feature bytes | Role |
|---|---|---|
| FF89:CC | 0/0/64 | Lighting control. Aurion's target. |
| FF89:10 | 0/0/17 | Vendor collection, purpose unknown. Never written. |
| 0059:01 | 0/0/51 | HID Lighting and Illumination (LampArray): Windows Dynamic Lighting. Never written by Aurion yet. |

## Packets (FF89:CC, 64-byte feature reports, report id 0xCC)

| Purpose | Bytes | Source |
|---|---|---|
| Info request | `CC 60 00`, then GET_FEATURE returns the info reply | OpenRGB `GigabyteRGBFusion2USBController.cpp` ~109 (GPL-2.0+, facts only) |
| Strip 2..5 calibration (5711) | `CC 61 00`, then GET_FEATURE | same, ~166 |
| LampArray off (if flags & 2) | `CC 48 00` | same, ~565 |
| Built-in effect off per strip | `CC 32 mask`, then 50 ms | same, ~531 |
| Apply (5711) | `CC 28 FF 07` | same, ~794 |
| LED count per header | `CC 34 b2 b3 b4`, two nibbles per byte, buckets 32/64/256/512/1024 = 0..4 | same, ~419-466 |
| Direct colours | `CC header lo hi count colours...`, header D_LED1 0x58, D_LED2 0x59, D_LED3 0x62, D_LED4 0x63; lo/hi = u16 LE byte offset (LED x 3); count = bytes (at most 57, 19 LEDs) | same, `SetStripColors` ~626-698 |
| Save to flash | `CC 5E` | same, ~549. Never sent unless the user asks. |

## Direct-colour sequence

Facts from OpenRGB `GigabyteRGBFusion2USBController.cpp` (constructor ~80-93, `SetLedCount` ~419-466, `SetStripBuiltinEffectState` ~490-535, `SetStripColors` ~626-698) and `RGBController_GigabyteRGBFusion2USB.cpp` ~1392 and ~1497:

1. `CC 48 00` when support flags & 0x02: LampArray (Windows Dynamic Lighting) off.
2. `CC 31 00`: beat (hardware audio sync) off.
3. `CC 34 b2 b3 b4`: LED count bucket per header, nibble 0 = D_LED1, 1 = D_LED2, 2 = D_LED3, 3 = D_LED4, 4 and 5 = onboard; bucket <=32 = 0, <=64 = 1, <=256 = 2, <=512 = 3, <=1024 = 4.
4. `CC 32 mask`: the whole built-in-effect-off mask, bits D_LED1 0x01, D_LED2 0x02, D_LED3 0x08, D_LED4 0x10, onboard 0x20 and 0x40; then wait 50 ms.
5. Direct colour packets per header.
6. `CC 28 z0 z0 z0 z0 z1 z1 z1 z1`: apply, with a u32 LE zone mask (zone_sel0) then a second u32 LE (zone_sel1), rest zero. After a direct-only update both are 0, so the bytes are `CC 28 00 00 00 00 00 00 00 00`. Source: OpenRGB `RGBController_GigabyteRGBFusion2USB.cpp` ~1524 calls `ApplyEffect()` after the per-header colour packets; `GigabyteRGBFusion2USBController.cpp` ~802-807 and `PktEffectApply` in `GigabyteRGBFusion2USBController.h` ~113-123 give the layout.

Strip calibration for D_LED3 and up comes from `CC 61 00` then GET_FEATURE: report id, 3 reserved bytes, then u32 LE calibration words for strips 2, 3, 4, 5 at offsets 4, 8, 12, 16. D_LED1 uses info calibration strip 0, D_LED2 strip 1.

## Info reply layout (64 bytes)

| Offset | Field |
|---|---|
| 0 | report id 0xCC |
| 1 | product |
| 2 | device_num |
| 3 | strip_detect |
| 4..8 | firmware, u32 LE |
| 8, 9, 10 | ARGB count nibble pairs |
| 11 | support flags |
| 12..40 | product name, NUL-padded |
| 40..44 | spare calibration |
| 44..48 | calibration strip 0, u32 LE |
| 48..52 | calibration strip 1, u32 LE |
| 52..56 | onboard RGB calibration, u32 LE |
| 56..60 | chip id, u32 LE |
| 60..64 | spare |

Calibration word: byte index of red = bits 16..24, green = 8..16, blue = 0..8. A word that is not a permutation of 0, 1, 2 is unreadable: keep the old value, never write it back.

## Board map

"X870E AORUS ELITE WIFI7", id 0x015001DF, layout `it5711_10`: three ARGB headers, LED_C and the chipset accent zone (OpenRGB `GigabyteFusion2USB_Devices.cpp`).

## Measured (owner's board, 2026-11-29)

- `aurion-probe fusion-static 255 255 255` ran the direct-colour sequence above (64 bucket, apply packet at the end); the controller accepted every report for D_LED1 to D_LED3. The strip 3 (D_LED4) calibration word is unreadable and was skipped.
- Commands land: the info reply's ARGB count bytes read `00 00 00` before and `11 11 00` after.
- The owner's Arctic Liquid Freezer did not change, with Windows Dynamic Lighting on or off. It also ignores a colour picked in Windows Dynamic Lighting, which drives this controller through LampArray. So the cooler is most likely not on this controller's ARGB headers, and the direct-colour sequence is still unproven by eye on this board: nothing visible is known to be connected to D_LED1 to D_LED3.

## Open questions

1. Real frame rate with three headers of up to 256 LEDs (14 reports per full header).
2. What FF89:10 is for.
3. Whether Windows Dynamic Lighting (0059:01) must be turned off in Settings, or `CC 48 00` is enough.
4. Where the owner's Liquid Freezer ARGB plug goes; until something visible sits on a D_LED header, direct colours cannot be confirmed.
