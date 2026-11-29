# Arctic Liquid Freezer A-RGB (no USB device; a plain 5 V ARGB chain)

Clean-room reference: facts only, written fresh. The cooler has no controller of its own, so there is no Arctic protocol; Aurion reaches it only through whatever ARGB output its plug sits on. This file says what the cooler is, where its plug can go on the owner's PC, and what is still unproven.

## What has lighting, by model

| Model | Radiator fans | LEDs per fan | Pump block / VRM fan | Total | Source |
|---|---|---|---|---|---|
| Liquid Freezer II A-RGB (240/280/360/420) | P12 or P14 PWM PST A-RGB | 12 | none: the VRM fan's translucent housing is not lit | 24 or 36 | KitGuru LF II 360 A-RGB review; ocinside LF II 240 A-RGB review (search summary: "12 RGB LED per fan, A-RGB 5V 3-pin") |
| Liquid Freezer III A-RGB (240/280/360/420) | P12 or P14 PWM PST A-RGB | 12 | VRM fan module on the pump: 12 LEDs. The pump itself has none; the "lit pump cap" is this fan | 36 (two fans) or 48 (three fans) | ocinside LF III 280 A-RGB review p.3; GamersNexus LF III review ("the pump cap now lights up") |
| Liquid Freezer III Pro A-RGB (240/280/360/420) | P12 Pro or P14 Pro A-RGB | 12, "Gen2 A-RGB", max 0.4 A | VRM fan: 12 LEDs, "Gen2 A-RGB", max 0.4 A | 360: 4 x 12 = 48, max 1.6 A | ocinside LF III Pro 360 A-RGB review p.2 (technical data table) and p.3 |

- Non-A-RGB versions of all three lines have no LEDs at all.
- Newest line found: Liquid Freezer III Pro (CE declaration dated 2025-03-06 on support.arctic.de). Nothing newer was found, but this was not searched exhaustively.
- AM5: the III and III Pro ship with AM5 offset mounting. The II also fits AM5, so the socket alone does not rule it out.

Telling them apart by eye:

| Look at | II A-RGB | III A-RGB | III Pro A-RGB |
|---|---|---|---|
| Small fan on the pump block | fixed, never lights | removable cap (magnets, spring pins), lights | same as III, lights |
| Radiator fan blades | 5 blades, no ring | 5 blades, no ring | 7 blades joined by an outer ring |
| Where the ARGB cable comes from | the radiator fans | the pump block (a soldered cable about 37 cm long) | the pump block |

## Electrical

| Fact | Value | Source |
|---|---|---|
| Interface | one standard 3-pin 5 V ARGB plug (5 V, data, gap, ground), to an "A-RGB Header" on the motherboard | Arctic Quick Start Guide AMD r1b for the LF III Pro (support.arctic.de); support.arctic.de/a-rgb_setup |
| Controller in the box | none; no USB, no Arctic software | KitGuru LF II review; a-rgb_setup page (Arctic points to motherboard software or SignalRGB) |
| Fan wiring (III, III Pro) | fan PWM and ARGB run inside the hose sleeve to the pump block; one 8-pin lead leaves the pump for PWM, one ARGB lead for lighting | ocinside LF III 280 p.3; Overclock3D LF III Pro review (search summary) |
| Plug retention | the RGB connectors have no clips and can work loose | ocinside LF III Pro 360 p.3 |
| Chain limit | Arctic rates 5 fans per header (current) | a-rgb_setup page |
| 12 V RGB | not compatible; never on the 4-pin 12 V header | a-rgb_setup page |

LED data protocol is ordinary single-wire ARGB (WS2812-style). "Gen2" LEDs also answer a Gen2 controller's strip detection; they still take a Gen1 stream.

## Paths on the owner's PC

### 1. Board headers (Gigabyte X870E AORUS ELITE WIFI7, manual rev. 1302)

| Silk-screen name | Type | Limits | Place on the board | Controller id (OpenRGB layout `it5711_10`) |
|---|---|---|---|---|
| ARGB_V2_1 | 3-pin 5 V addressable, Gen2 | 3 A, 256 LEDs | bottom edge, left, next to F_AUDIO | D_LED1, direct command 0x58 |
| ARGB_V2_2 | 3-pin 5 V addressable, Gen2 | 3 A, 256 LEDs | right edge, upper part, near the RST button and debug display | D_LED2, 0x59 |
| ARGB_V2_3 | 3-pin 5 V addressable, Gen2 | 3 A, 256 LEDs | bottom edge, left, next to ARGB_V2_1 | D_LED3, 0x62 |
| LED_C | 4-pin 12 V RGB | 2 A, 2 m | bottom edge | effect zone 5 only; cannot drive the cooler |

- Sources: manual pages 4 and 23-24 (download.gigabyte.com `mb_manual_x870e-aorus-elite-wifi7-ice_1302_e.pdf`); OpenRGB `GigabyteFusion2USB_Devices.cpp` ~52-122 (zones) and ~6567-6605 (layout and board entry) (GPL-2.0+, facts only).
- The board has exactly three ARGB headers and one controller. There is no D_LED4 (0x63) and no second ARGB zone or second controller; `aurion-probe list` shows one 048D:5711. Header 0x63 addresses nothing here.
- That silk-screen ARGB_V2_n equals D_LEDn rests on OpenRGB's layout table alone.
- Manual note: never mix Gen1 and Gen2 strips on one header.

### 2. Lian Li UNI HUB SL-Infinity

| Port | Direction | Use for the cooler |
|---|---|---|
| 3-pin 5 V ARGB + 4-pin PWM lead to the motherboard | input ("motherboard sync") | none; it is the hub listening to a board header |
| 4 fan-group ports, 7-pin | output, Lian Li plug | none without a third-party 7-pin adapter |
| 2 SM-type ports, "SYNC 2" and "SYNC 4", 5 W each | ARGB output mirroring fan group 2 or 4 | possible with an SM-to-ARGB adapter; 5 W is 1 A, under the cooler's 1.6 A maximum |

Source: lian-li.com/product/uni-fan-sl-infinity (controller diagram text). If the cooler sat on a SYNC port it would follow that fan group's colours: `aurion-probe lianli-static` would already have changed it.

### 3. Anything else

- A case's built-in ARGB hub or button controller: a small board behind the motherboard tray, SATA powered, many 3-pin sockets. In button mode it ignores its motherboard input.
- Sapphire Nitro+ RX 9070 XT: its 3-pin socket is an input for motherboard sync, not an output (sapphiretech.com product page, search summary).
- No Gigabyte, Lian Li, Arctic, SignalRGB or OpenRGB software is installed on the owner's machine (checked Program Files, ProgramData, AppData and the uninstall registry, 2026-11-29), so no vendor binary was read.

## Check of the IT5711 direct sequence against OpenRGB

Compared `crates/aurion-drivers/src/gigabyte_it57xx.rs` and `aurion-probe fusion-static` with OpenRGB master `GigabyteRGBFusion2USBController.cpp` / `.h` and `RGBController_GigabyteRGBFusion2USB.cpp` (GPL-2.0+, facts only). liquidctl `rgb_fusion2.py` covers only 5702 and 8297 in effect mode and says nothing about the 5711 or direct colours.

| Item | OpenRGB | Aurion | Verdict |
|---|---|---|---|
| Direct header ids | 0x58, 0x59, 0x62, 0x63 (`GigabyteFusion2USB_Devices.h` ~40-56) | same | match |
| Packet: id, header, u16 LE byte offset, byte count, 19 LEDs | `PktRGB` `.h` ~147-160; `SetStripColors` ~626-700 | same | match |
| Calibration word: red index bits 16-23, green 8-15, blue 0-7, colour written at 5 + 3i + index | ~660-690 | same | match |
| LED-count packet and buckets | `SetLedCount` ~419-466 | same nibbles | match |
| Effect-off mask bits | 0x01, 0x02, 0x08, 0x10, 0x20, 0x40 (~472-535) | 0x1B (headers only) | fine for headers |
| Lamp array off, beat off | constructor ~79-93 | same | match |
| Controller reset | constructor calls `ResetController` ~835-850: `CC 20 00` to `CC 27 00`, `CC 90 00` to `CC 92 00`, then `CC 28 FF 07` | not sent | difference |
| Apply after direct | `CC 28` + zone mask of the effect zones touched (~788-807) | `CC 28` + zero mask | no known effect on direct colours |
| Gen2 scan | off by default (`RGBController_...` ~806-836); opcodes 0x38 + {4,5,0,1}, info +2 (~887-975) | not sent | not needed for a Gen1 stream |

No byte-level mistake was found. The one real difference is the missing reset; whether the firmware needs it before direct colours show is unknown. The owner's controller reports `strip_detect` 1, flags 0x03, firmware "IT5711-GIGABYTE V1.0.19.6", calibration strips 0 and 1 = 0x00010002 (G, R, B) (`aurion-probe fusion-info`, 2026-11-29): by OpenRGB's `SupportsGen2` (~860) this is a Gen2-capable controller.

## Not verified

- Which Liquid Freezer the owner has, and where its ARGB plug is.
- Order of LEDs along the chain (VRM fan first or last, which radiator fan first, direction within a fan). No source states it.
- Whether the LF III ARGB lead has a pass-through socket.
- Whether the IT5711 treats a detected Gen2 strip differently from a Gen1 strip for direct colours.
- Whether the IT5711's LampArray (Windows Dynamic Lighting) covers the ARGB headers at all; if it does not, the Dynamic Lighting test says nothing about the plug.
- That the hub's SYNC ports accept non-Lian-Li devices; Lian Li names only its own.

Colour byte order of the effect packet's colour word, since checked: blue, green, red, 0 (`RGBToBGRColor` in OpenRGB `RGBControllerInterface.h` ~31; see `gigabyte-it5711.md`, Static effect).

## Open questions

1. What do the cooler's lights show right now: dark, a fixed colour, or a moving rainbow? Dark means no data (unplugged, or a header that is off); lit and unchanging means something other than the IT5711 feeds it.
2. Did the cooler change when `aurion-probe lianli-static` turned the Lian Li fans red?
3. Is the hub's own 3-pin sync lead on a board header? If so, the hub in motherboard mode (`E0 10 61 01`, see `lianli-sl-infinity.md`) makes the Lian Li fans a visible test load for the IT5711 direct sequence.
4. Does the direct sequence need `ResetController` first on this firmware?
