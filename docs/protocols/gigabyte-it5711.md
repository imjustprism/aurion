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
| Fast apply, all zones (5711) | `CC 28 FF 07`: the last report of the controller reset, sent by `ApplyEffect(true)`. Not the apply after a direct or effect update (that is `CC 28` + zone masks, below) | same, `ApplyEffect` ~788-799, called from `ResetController` ~849 |
| Clear effect register | `CC reg 00 00`, reg 0x20..0x27 and (5711) 0x90..0x92 | same, `ResetController` ~835-850 |
| Static effect per zone | `CC reg zone0 zone1 00 01 max min colour0 ...`, see "Static effect" | same, `SetLEDEffect` ~716-783; `.h` `PktEffect` ~216-283 |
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

## Controller reset (sent before the confirmed static effect; not proven necessary)

OpenRGB's constructor (`GigabyteRGBFusion2USBController.cpp` ~79-94) sends, after the info request: `CC 48 00` when flags & 0x02, then `ResetController()`, then `CC 31 00` (beat off). `ResetController` (~835-850) sends, with no delay between reports:

| # | Report (rest zero to 64 bytes) | Meaning |
|---|---|---|
| 1-8 | `CC 20 00 00` .. `CC 27 00 00` | clear the effect register of effect zones 0..7 (LED1..LED8; the ARGB headers D_LED1..D_LED3 are zones 5, 6, 7) |
| 9-11 | `CC 90 00 00`, `CC 91 00 00`, `CC 92 00 00` | IT5711 only (`product_id == 0x5711`): clear effect zones 8, 9, 10 (D_LED4 or LED9, LED10, LED11) |
| 12 | `CC 28 FF 07` | fast apply (`ApplyEffect(true)`, ~792-795): the IT5711 form; other chips get `CC 28 FF 00` |

What a cleared register does (effect type 0, `EFFECT_NONE`, `.h` ~43) is not documented beyond that. OpenRGB also calls `ResetController` after writing calibration (~390), followed by a flash save; Aurion never sends that path. `aurion-probe fusion-reset` sends rows 1-12 only, `MIN_REPORT_GAP` (2 ms) apart.

## Static effect (confirmed by eye on the owner's board, 2026-11-29)

Packet `PktEffect` (`GigabyteRGBFusion2USBController.h` ~216-283, packed, 64 bytes, multi-byte fields little-endian):

| Offset | Field | Static value |
|---|---|---|
| 0 | report id | 0xCC |
| 1 | effect register: 0x20 + zone for zones 0..7, 0x90 + (zone - 8) for zones 8..10 (`Init` ~246-281) | D_LED1 0x25, D_LED2 0x26, D_LED3 0x27, D_LED4 0x90 |
| 2..6 | zone0, u32 LE, `1 << zone` | D_LED1 0x20, D_LED2 0x40, D_LED3 0x80, D_LED4 0x100 |
| 6..10 | zone1, u32 LE | 0 |
| 10 | reserved | 0 |
| 11 | effect type (`EffectType`, `.h` ~40-54: 0 none, 1 static, 2 pulse, 3 blinking, 4 colour cycle, 6 wave, 8 random, 9..12 wave1..4, 15 double flash) | 1 |
| 12 | max brightness | 0xFF from OpenRGB's static path |
| 13 | min brightness | 0 |
| 14..18 | colour 0, u32 LE | see below |
| 18..22 | colour 1, u32 LE | 0 |
| 22..30 | period 0..3, u16 LE each (fade in, fade out, hold, period 3), ms | 0 |
| 30..34 | effect params 0..3 (param 0 = 7 for random colour) | 0 |
| 34..64 | padding | 0 |

Colour byte order: OpenRGB's `RGBColor` is `0x00BBGGRR` (`RGBControllerInterface.h` ~23-29, `ToRGBColor`); `SetLEDEffect` (~731) stores `RGBToBGRColor(colour)`, which swaps red and blue into `0x00RRGGBB` (`RGBControllerInterface.h` ~31). Stored little-endian, the bytes at 14..18 are blue, green, red, 0. No calibration word is applied to effect colours. White (`FF FF FF`) does not depend on the order, so test white first.

Zone numbers come from `GigabyteFusion2USB_Devices.h` ~38-54 (`HDR_D_LED1` 5, `HDR_D_LED2` 6, `HDR_D_LED3` 7, `HDR_D_LED4` 8); the it5711_10 layout puts ARGB_V2_1..3 on `HDR_D_LED1..3` (`GigabyteFusion2USB_Devices.cpp` ~52-122, ~6567-6580). That board has no D_LED4; zone 8 / register 0x90 is documented for boards that have one and is never sent by `fusion-effect`.

Sequence, from `RGBController_GigabyteRGBFusion2USB.cpp` `DeviceUpdateLEDs` ~1488-1524 (effect branch): per header `SetStripBuiltinEffectState(hdr, true)` (clears the header's bit in the `CC 32` mask; the controller sends `CC 32 mask` and waits 50 ms only when the mask changes, ~525-533), then `SetLEDEffect(hdr, ...)`; after every header one `ApplyEffect()` (~788-806): `CC 28 zone_sel0 zone_sel1`, zone_sel0 = the OR of the zones just set, then cleared.

`aurion-probe fusion-effect R G B` sends, `MIN_REPORT_GAP` (2 ms) apart: `CC 60 00` (info, read back), `CC 48 00` if flags & 0x02, `CC 31 00`, `CC 32 00` (built-in effects on for every zone, onboard bits included), 50 ms, the static effect for D_LED1, D_LED2, D_LED3 at brightness 0xFF, then `CC 28 E0 00 00 00 00 00 00 00`. For white the effect reports start:

```
CC 25 20 00 00 00 00 00 00 00 00 01 FF 00 FF FF FF 00   (D_LED1, rest zero)
CC 26 40 00 00 00 00 00 00 00 00 01 FF 00 FF FF FF 00   (D_LED2)
CC 27 80 00 00 00 00 00 00 00 00 01 FF 00 FF FF FF 00   (D_LED3)
```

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
- Confirmed by the owner, 2026-11-29: after `aurion-probe fusion-reset` followed by `aurion-probe fusion-effect 255 255 255`, the Arctic Liquid Freezer changed from its moving rainbow to white. So the cooler is on one of ARGB_V2_1 to ARGB_V2_3, the rainbow was the controller's built-in effect, and the static effect path works on this board. The earlier conclusion in the line above (cooler not on these headers) was wrong.
- Not separated yet: a first `fusion-effect` run without the reset was sent a few minutes earlier and the owner did not report a change before the reset run, so the reset may be required, or the first run may have worked unseen. Which header the cooler is on, and the effect colour order (white does not show it), are also still open.
- Direct colours remain unproven by eye: the earlier direct-colour run left the built-in rainbow showing.

## Open questions

1. Real frame rate with three headers of up to 256 LEDs (14 reports per full header).
2. What FF89:10 is for.
3. Whether Windows Dynamic Lighting (0059:01) must be turned off in Settings, or `CC 48 00` is enough.
4. Where the owner's Liquid Freezer ARGB plug goes; until something visible sits on a D_LED header, direct colours cannot be confirmed.
5. Whether the IT5711 needs the controller reset before direct colours or effects show, and whether a static effect shows where direct colours did not.
6. What the effect registers hold after a reset (OpenRGB names no state), and whether `CC 32 00` (built-in effects on for the onboard zones too) changes LED_C or the chipset accent.

## Aurion's driver (`aurion-drivers` `Board`)

Three units, the owner's headers D_LED1 to D_LED3 (`BOARD_HEADERS`), each one colour as the static built-in effect at brightness `FF`, the path confirmed by eye on 2026-11-29. The service (`aurion-service` `family::read_board`, `check_board`, `start_board`) and `aurion-probe fusion-effect` run the same code. Start, in order:

1. `CC 60 00` and a feature read of the info reply. The controller must call itself `IT5711-GIGABYTE V1.0.19.6` (`OWNER_CONTROLLER`, the name `aurion-probe fusion-info` read on the owner's board, 2026-11-29); any other controller is listed with no headers and nothing more is sent. This read comes before the reset, unlike the proven run, for one reason: to know which controller it is before sending it anything that changes it. It is a request that only reads; `fusion-info` sent it many times on the owner's board with no change seen.
2. The controller reset (rows 1-12 above): the proven run's `aurion-probe fusion-reset`.
3. What the proven run's `aurion-probe fusion-effect` sent, byte for byte: `CC 60 00` and the info read again (checked again), `CC 48 00` when flags & 0x02, `CC 31 00`, `CC 32 00`, then the 50 ms settle, which the transport waits out (the report carries it). A frame sends the static effect of each header whose colour changed, then one `CC 28` apply naming those headers' zones. Restore sends the static effect in `00 00 00` on all three and the apply: lights off, still as the board's own built-in effect. Direct colours are not used; calibration and the flash save (`CC 5E`) are never sent. Pacing: `MIN_REPORT_GAP` 2 ms and `MAX_FRAME_RATE` 10 Hz, Aurion's own cautious choices, unmeasured.
