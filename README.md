# Aurion

Blazing fast, free RGB lighting control for your PC. Written in Rust, drawn with GPUI, built by its community, with no ads, no account and no telemetry.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/showcase-light.png">
  <img alt="The Aurion window: a fan hub's four ports and the Rainbow effect's controls" src="docs/assets/showcase-dark.png">
</picture>

Aurion talks to your lighting hardware through drivers it owns, keeps your lighting alive with a small background service, and gives you one quiet window to set it all.

> **Status: early development.** Aurion lights a small set of real devices today and is not ready for daily use. Windows 11 x64 only for now; Linux is planned.

## Why

Most RGB software is heavy, shows ads, wants an account, or only speaks to one vendor's parts. Aurion is the opposite:

- **Blazing fast.** Rust from the driver to the pixel. A per-user service that idles near zero CPU, and a native window drawn on the GPU with [GPUI](https://www.gpui.rs/), the toolkit behind the Zed editor. No browser engine inside.
- **Free and ad free.** No account, no telemetry, no upsell. It never phones home.
- **Its own drivers.** Aurion does not bridge to another RGB program and does not ship WinRing0.
- **Careful with your hardware.** It never scans a bus, never sends a byte whose meaning is not written down, never writes to device flash unless you ask, and puts every device back in a defined state on exit.
- **Open.** Every protocol Aurion speaks is documented in [`docs/protocols/`](docs/protocols/), written fresh from the project's own captures and reverse engineering.

## What works today

| Device | Connection | Today |
|---|---|---|
| Lian Li UNI HUB SL-Infinity | USB HID | one colour per port |
| Gigabyte motherboards with the IT5711 controller | USB HID | one colour per ARGB header |
| Sapphire NITRO+ RX 9070 XT | GPU I2C through the AMD driver | one colour for the card |

Per-LED effects, more devices and more vendors come next. If your device is not listed, Aurion leaves it alone.

## How it is built

- `aurion-service` owns the devices: an engine thread renders, one thread per device writes, and nothing runs when nothing animates.
- `aurion` is the window. It is only a view; it talks to the service over a per-user named pipe and never touches a device.
- `aurion-drivers` holds the device protocols as pure packet encoders and parsers, tested against written-out bytes.
- `aurion-hal` is the only crate that calls the operating system.

## Build from source

You need Rust (the toolchain is pinned in `rust-toolchain.toml`) and Windows 11 x64.

```sh
cargo build --release
```

Start `target/release/aurion.exe`; it starts the service beside it. To look around without touching any hardware, run the window with sample devices:

```sh
cargo run --release -p aurion-ui -- --samples
```

## Contribute

Aurion is developed in the open and help is welcome: drivers for the parts you own, protocol captures, effects, testing.

- Read `CLAUDE.md` first; it holds the development rules for people and coding agents alike.
- `python scripts/gate.py` must be green before every commit.
- A new device starts with a protocol document in `docs/protocols/` that names its sources. Code is never copied from GPL or unlicensed projects; facts are written fresh.

## Licence

Aurion is free software under the [GNU General Public License, version 3 or later](LICENSE). Bundled fonts and icons keep their own licences, named beside them.
