# Lian Li UNI HUB SL-Infinity (0CF2:A102)

Clean-room reference: facts only, written fresh. Drivers are written from this file.

## Interface (measured on the owner's hub, firmware string "LianLi-SL-infinity-v1.4", 2026-11-29)

| Usage page:usage | In/out/feature bytes |
|---|---|
| FF72:A1 | 65/353/7 |

The 7-byte feature report fits every command (at most 6 bytes); the 353-byte output report fits a colour packet. This settles the shape of open question 1 below but not which one the firmware acts on.

## Topology

4 ports, up to 4 fans per port, 20 LEDs per fan: inner ring 8, outer ring 12. Sub-channel = 2 x port (inner), 2 x port + 1 (outer). Colour byte order R, B, G.

## Packets (report id 0xE0)

| Purpose | Bytes | Source |
|---|---|---|
| Fan count | `E0 10 60 port+1 count` | sgtaziz/lian-li-linux `ene6k77/controller.rs` 118 (MIT) |
| Lighting source | `E0 10 61 00` software, `01` motherboard ARGB | uni-sync `devices/mod.rs` 89 (MIT); lian-li-linux `group_rgb.rs` 435 |
| Ring colours | `E0, 0x30 + sub, LEDs of fans 0..3 in R B G` (inner 96 bytes, outer 144 bytes), padded to the output length | SignalRGB plugin `LianLi_SL_Infinity_V0.8.js` 228-257 (no licence: facts only) |
| Apply static | `E0, 0x10 + sub, 01 (static), 02 (speed), 00 (direction), 00 (brightness 100%)` | OpenRGB `LianLiUniHubSLInfinityController.cpp` 295-313 (GPL-2.0+: facts only) |
| Firmware query | feature `E0 50 01`, then read | lian-li-linux `controller.rs` 75-85 |
| Fan mode | `E0 10 62 mask`, mask 0x10 << port manual, 0x11 << port motherboard PWM | uni-sync 111, liquidctl `lianli_uni.py` 106 (GPL-3.0+: facts only) |
| Fan duty | `E0 0x20 + port 00 percent` | uni-sync 133 |
| RPM | feature `E0 50 00`, then read input 0xE0: four big-endian u16 from byte 1 | lian-li-linux 155-172 |

Brightness cap: R + G + B at most 460 per LED (OpenRGB, "manufacturer limits"). Delays others use between reports: 5 to 20 ms.

## Open questions

1. Answered 2026-11-29 on the owner's hub: commands as 7-byte feature reports work. `aurion-probe lianli-static 255 0 0` (lighting source software, then per port and ring: colours as output report, apply static as feature report, 5 ms gaps, no fan-count packet) turned every fan red. Red confirms only the R byte's place; B vs G order is still unconfirmed.
2. Is the frame commit `E0 60 00 01` required? Only lian-li-linux sends it.
3. Real frame rate with all four ports (estimate 10 to 15 fps).
4. Behaviour with L-Connect 3 running at the same time.

## Aurion's driver (`aurion-drivers` `Hub`)

Four units, one per port: every fan slot of a port shows its port's colour as the static effect, the path `aurion-probe lianli-static` proved; the probe now runs the service's own start and driver, and its unproven `--commands output` flag is gone. Before the first frame: `E0 10 61 00` (lighting source software) as a feature report. A port that changed gets, inner ring first then outer: its ring colours as an output report (R, B, G, capped at R + G + B 460, zero tail), then `E0 10+sub 01 02 00 00` as a feature report. Restore sends the same four reports per port with every LED `00 00 00`: lights off as the static effect. Pacing: `MIN_REPORT_GAP` 5 ms and `MAX_FRAME_RATE` 10 Hz, Aurion's cautious choice from the 10 to 15 estimate in open question 3. Fans per port are not read from the hub, so the driver claims ports, not fans.
