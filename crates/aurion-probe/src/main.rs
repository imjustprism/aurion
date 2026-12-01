//! M0 hardware spike: lists HID interfaces, reads the first targets' state and sets a static colour.
//!
//! `aurion-probe list` prints every HID interface with its ids, usage and
//! report lengths. `aurion-probe fusion-info` asks the Gigabyte IT5711 for its
//! info report. `aurion-probe fusion-static R G B` shows one colour on every
//! IT5711 ARGB header in direct mode. `aurion-probe fusion-reset` sends the
//! IT5711 controller reset. `aurion-probe fusion-effect R G B` shows one colour
//! on `D_LED1` to `D_LED3` as a static built-in effect. `aurion-probe
//! lianli-static R G B [--commands output]` shows one colour on every Lian Li
//! SL-Infinity fan. All stay in volatile state only. `aurion-probe nitro-info`
//! reads the Sapphire NITRO+ RX 9070 XT's lighting registers over ADL and
//! writes nothing. `aurion-probe nitro-static R G B` shows one colour on it in
//! custom mode, and `aurion-probe nitro-release EFFECT` hands it back to one
//! of its own effects; neither sends a save command.

use std::io::{self, Write};
use std::process::ExitCode;

use aurion_core::{ProductId, ReportKind, Rgb8, SmbusByteWrite, Usage, UsagePage, VendorId};
use aurion_drivers::{
    gigabyte_it57xx as fusion, lianli_ene6k77 as lianli, sapphire_nitro_glow_v3 as nitro,
};
use aurion_hal::link::Paced;
use aurion_hal::pacing::{Pacer, settle};
use aurion_hal::{AdlI2c, GpuError, HidDevice, HidError, HidInfo, MatchedCard};
use thiserror::Error;

/// The usage line printed for a command line Aurion does not understand.
const USAGE_TEXT: &str = "usage: aurion-probe <list | fusion-info | fusion-static R G B | fusion-reset | fusion-effect R G B | lianli-static R G B [--commands output] | nitro-info | nitro-static R G B | nitro-release <rainbow|runway|colour-cycle|serial|sapphire-blue|off>>";

/// LEDs `fusion-static` lights on each IT5711 header.
const FUSION_LEDS: usize = 64;

/// The ARGB headers of the owner's board (OpenRGB layout `it5711_10`), which `fusion-effect` lights.
const EFFECT_HEADERS: [fusion::Header; 3] = [
    fusion::Header::Dled1,
    fusion::Header::Dled2,
    fusion::Header::Dled3,
];

/// Why a probe command failed.
#[derive(Debug, Error)]
enum ProbeError {
    /// The command line named no known command or had bad arguments.
    #[error("{USAGE_TEXT}")]
    Usage,
    /// A colour channel was not a number from 0 to 255.
    #[error("colour channel {0:?} is not a number from 0 to 255")]
    BadChannel(String),
    /// A HID call failed.
    #[error(transparent)]
    Hid(#[from] HidError),
    /// Writing to stdout failed.
    #[error("writing output failed: {0}")]
    Output(#[from] io::Error),
    /// The device was not found.
    #[error("no {0} interface found")]
    NotFound(&'static str),
    /// The device's reply did not parse.
    #[error(transparent)]
    Info(#[from] fusion::InfoError),
    /// The IT5711's direct colours could not be encoded.
    #[error(transparent)]
    Direct(#[from] fusion::DirectError),
    /// A display adapter lookup or GPU I2C call failed.
    #[error(transparent)]
    Gpu(#[from] GpuError),
    /// More than one present display adapter matches a GPU driver's id table.
    #[error("{count} display adapters match the {name} id table; refusing to pick one")]
    Ambiguous {
        /// The card looked for.
        name: &'static str,
        /// Adapters that matched.
        count: usize,
    },
    /// Reading one Nitro Glow register failed; nothing was retried.
    #[error("reading register 0x{register} failed: {source}", register = .register.offset())]
    NitroRead {
        /// The register.
        register: nitro::Register,
        /// Why.
        source: GpuError,
    },
    /// Writing one Nitro Glow register failed; nothing was retried and nothing after it was sent.
    #[error("writing {value:#04x} to register 0x{register} failed: {source}", register = .write.register, value = .write.value)]
    NitroWrite {
        /// The write that failed.
        write: SmbusByteWrite,
        /// Why.
        source: GpuError,
    },
    /// The Nitro Glow registers do not form a state Aurion knows.
    #[error(transparent)]
    NitroState(#[from] nitro::StateError),
}

/// A HID interface Aurion has a driver for.
#[derive(Clone, Copy, Debug)]
struct Target {
    /// Name shown to the user.
    name: &'static str,
    /// USB vendor id.
    vendor: VendorId,
    /// USB product id.
    product: ProductId,
    /// Usage page of the control collection.
    usage_page: UsagePage,
    /// Usage of the control collection.
    usage: Usage,
}

impl Target {
    /// Returns whether `info` is this target's control interface.
    fn matches(&self, info: &HidInfo) -> bool {
        (info.vendor, info.product, info.usage_page, info.usage)
            == (self.vendor, self.product, self.usage_page, self.usage)
    }

    /// Opens this target's control interface.
    ///
    /// # Errors
    ///
    /// [`ProbeError::NotFound`] when no interface matches, else the HID error.
    fn open(&self) -> Result<HidDevice, ProbeError> {
        let info = aurion_hal::enumerate()?
            .devices
            .into_iter()
            .find(|d| self.matches(d))
            .ok_or(ProbeError::NotFound(self.name))?;
        Ok(HidDevice::open(info)?)
    }
}

/// The Lian Li UNI HUB SL-Infinity's control interface.
const LIANLI: Target = Target {
    name: "Lian Li SL-Infinity control",
    vendor: lianli::VENDOR,
    product: lianli::SL_INFINITY,
    usage_page: lianli::USAGE_PAGE,
    usage: lianli::USAGE,
};

/// The Gigabyte IT5711's control interface.
const FUSION: Target = Target {
    name: "Gigabyte IT5711 control",
    vendor: fusion::VENDOR,
    product: fusion::IT5711,
    usage_page: fusion::USAGE_PAGE,
    usage: fusion::USAGE,
};

/// Prints every HID interface, then the ones that refused a query.
///
/// # Errors
///
/// [`ProbeError`] when listing fails or stdout cannot be written.
fn list(out: &mut impl Write) -> Result<(), ProbeError> {
    let found = aurion_hal::enumerate()?;
    writeln!(out, "# vid:pid  page:usage  in/out/feature  product")?;
    for d in &found.devices {
        let l = d.lengths;
        let name = d.product_name.as_deref().unwrap_or("-");
        let tag = [LIANLI, FUSION]
            .into_iter()
            .find(|t| t.matches(d))
            .map_or("", |t| t.name);
        writeln!(
            out,
            "{}:{}  {}:{}  {}/{}/{}  {name}  {tag}",
            d.vendor, d.product, d.usage_page, d.usage, l.input, l.output, l.feature,
        )?;
    }
    writeln!(
        out,
        "# {} interfaces, {} refused a query",
        found.devices.len(),
        found.refused.len()
    )?;
    Ok(())
}

/// Sends the IT5711 info request and prints the parsed reply.
///
/// # Errors
///
/// [`ProbeError`] when the controller is missing, a transfer fails or the reply does not parse.
fn fusion_info(out: &mut impl Write) -> Result<(), ProbeError> {
    let mut device = FUSION.open()?;
    device.write(ReportKind::Feature, &fusion::info_request())?;
    let reply = device.read_feature(fusion::REPORT_ID)?;
    let parsed = fusion::parse_info(&reply)?;
    writeln!(out, "{parsed:#x?}")?;
    for (strip, word) in parsed.calibration.iter().enumerate() {
        let order = fusion::ColourOrder::from_calibration(*word);
        writeln!(out, "calibration {strip}: {:#010x} -> {order:?}", word.0)?;
    }
    Ok(())
}

/// Parses one colour channel from the command line.
///
/// # Errors
///
/// [`ProbeError::Usage`] when it is missing, [`ProbeError::BadChannel`] when it is not 0 to 255.
fn channel(arg: Option<&String>) -> Result<u8, ProbeError> {
    let text = arg.ok_or(ProbeError::Usage)?;
    text.parse()
        .map_err(|_| ProbeError::BadChannel(text.clone()))
}

/// Parses the `R G B` colour at the start of `args`.
///
/// # Errors
///
/// [`ProbeError::Usage`] when a channel is missing, [`ProbeError::BadChannel`] when one is not 0 to 255.
fn colour(args: &[String]) -> Result<Rgb8, ProbeError> {
    Ok(Rgb8::new(
        channel(args.first())?,
        channel(args.get(1))?,
        channel(args.get(2))?,
    ))
}

/// Waits out `pacer`, then sends `report` to `device` as a feature report.
///
/// # Errors
///
/// [`HidError`] when the write fails.
fn send_feature(device: &mut HidDevice, pacer: &mut Pacer, report: &[u8]) -> Result<(), HidError> {
    pacer.wait();
    device.write(ReportKind::Feature, report)
}

/// Sends `request` to the IT5711, then returns the feature report it answers with.
///
/// # Errors
///
/// [`HidError`] when the write or the read fails.
fn fusion_query(
    device: &mut HidDevice,
    pacer: &mut Pacer,
    request: &[u8],
) -> Result<Vec<u8>, HidError> {
    send_feature(device, pacer, request)?;
    device.read_feature(fusion::REPORT_ID)
}

/// Shows `args`' colour on the first [`FUSION_LEDS`] LEDs of every IT5711 header in direct mode.
///
/// Reads the info and calibration replies, turns `LampArray`, beat mode and
/// the built-in effects off, sets every header's LED-count bucket, waits
/// [`fusion::EFFECT_SWITCH_SETTLE`], then sends each header's direct colours
/// in the order its own calibration word gives. A header whose word is
/// unreadable is skipped, never guessed, and one apply packet
/// ([`fusion::apply_direct`]) ends the update. Reports are
/// [`fusion::MIN_REPORT_GAP`] apart; nothing is saved to flash.
///
/// # Errors
///
/// [`ProbeError`] when the arguments are bad, the controller is missing, a
/// transfer fails or a reply does not parse.
fn fusion_static(args: &[String], out: &mut impl Write) -> Result<(), ProbeError> {
    let colour = colour(args)?;
    let bucket = fusion::LedBucket::for_leds(FUSION_LEDS)
        .ok_or(fusion::DirectError::TooManyLeds { count: FUSION_LEDS })?;
    let mut device = FUSION.open()?;
    let mut pacer = Pacer::new(fusion::MIN_REPORT_GAP);
    let info_reply = fusion_query(&mut device, &mut pacer, &fusion::info_request())?;
    let info = fusion::parse_info(&info_reply)?;
    let strips_reply = fusion_query(&mut device, &mut pacer, &fusion::calibration_request())?;
    let strips = fusion::parse_calibration(&info, &strips_reply)?;
    if info.support_flags & fusion::SUPPORTS_LAMP_ARRAY != 0 {
        send_feature(&mut device, &mut pacer, &fusion::lamp_array_off())?;
    }
    send_feature(&mut device, &mut pacer, &fusion::beat_off())?;
    send_feature(&mut device, &mut pacer, &fusion::led_counts([bucket; 4]))?;
    let effects_off = fusion::builtin_effects_off(&fusion::Header::ALL);
    send_feature(&mut device, &mut pacer, &effects_off)?;
    settle(fusion::EFFECT_SWITCH_SETTLE);
    let colours = [colour; FUSION_LEDS];
    let mut reports = Vec::with_capacity(FUSION_LEDS.div_ceil(fusion::LEDS_PER_PACKET));
    for header in fusion::Header::ALL {
        let Some(order) = strips.order(header.strip()) else {
            writeln!(out, "{header:?}: calibration unreadable, skipped")?;
            continue;
        };
        fusion::direct_colours(header, &colours, order, &mut reports)?;
        for report in &reports {
            send_feature(&mut device, &mut pacer, report)?;
        }
        writeln!(
            out,
            "{header:?}: sent {colour:?} to {FUSION_LEDS} LEDs in {} reports",
            reports.len()
        )?;
    }
    send_feature(&mut device, &mut pacer, &fusion::apply_direct())?;
    Ok(())
}

/// Sends `report` to the IT5711 like [`send_feature`], then prints it as hex.
///
/// # Errors
///
/// [`ProbeError`] when the write fails or stdout cannot be written.
fn send_shown(
    device: &mut HidDevice,
    pacer: &mut Pacer,
    report: &[u8],
    out: &mut impl Write,
) -> Result<(), ProbeError> {
    send_feature(device, pacer, report)?;
    write!(out, "sent")?;
    for byte in report {
        write!(out, " {byte:02X}")?;
    }
    writeln!(out)?;
    Ok(())
}

/// Sends OpenRGB's IT5711 controller reset ([`fusion::reset_reports`]) and prints each report.
///
/// Reports are [`fusion::MIN_REPORT_GAP`] apart; nothing is saved to flash.
///
/// # Errors
///
/// [`ProbeError`] when the controller is missing, a write fails or stdout cannot be written.
fn fusion_reset(out: &mut impl Write) -> Result<(), ProbeError> {
    let mut device = FUSION.open()?;
    let mut pacer = Pacer::new(fusion::MIN_REPORT_GAP);
    for report in fusion::reset_reports() {
        send_shown(&mut device, &mut pacer, &report, out)?;
    }
    Ok(())
}

/// Shows `args`' colour on [`EFFECT_HEADERS`] as a static built-in effect at full brightness.
///
/// Reads the info reply, turns `LampArray` (when the firmware supports it)
/// and beat mode off, turns built-in effects on for every zone, waits
/// [`fusion::EFFECT_SWITCH_SETTLE`], then sends each header's static effect
/// and one apply packet naming those headers. Every report is printed as hex
/// as it is sent, [`fusion::MIN_REPORT_GAP`] apart; nothing is saved to flash.
///
/// # Errors
///
/// [`ProbeError`] when the arguments are bad, the controller is missing, a
/// transfer fails or the reply does not parse.
fn fusion_effect(args: &[String], out: &mut impl Write) -> Result<(), ProbeError> {
    let colour = colour(args)?;
    let mut device = FUSION.open()?;
    let mut pacer = Pacer::new(fusion::MIN_REPORT_GAP);
    send_shown(&mut device, &mut pacer, &fusion::info_request(), out)?;
    let info = fusion::parse_info(&device.read_feature(fusion::REPORT_ID)?)?;
    if info.support_flags & fusion::SUPPORTS_LAMP_ARRAY != 0 {
        send_shown(&mut device, &mut pacer, &fusion::lamp_array_off(), out)?;
    }
    send_shown(&mut device, &mut pacer, &fusion::beat_off(), out)?;
    send_shown(
        &mut device,
        &mut pacer,
        &fusion::builtin_effects_off(&[]),
        out,
    )?;
    settle(fusion::EFFECT_SWITCH_SETTLE);
    for header in EFFECT_HEADERS {
        let report = fusion::static_effect(header, colour, fusion::Brightness::FULL);
        send_shown(&mut device, &mut pacer, &report, out)?;
    }
    let apply = fusion::apply_effect(&EFFECT_HEADERS);
    send_shown(&mut device, &mut pacer, &apply, out)?;
    Ok(())
}

/// Shows `args`' colour on every fan of the SL-Infinity as a static effect.
///
/// Takes lighting from the motherboard, then for each port and ring sends the
/// ring's colours as an output report and the static-apply command, with
/// [`lianli::MIN_REPORT_GAP`] between reports. Nothing is saved to the hub.
///
/// # Errors
///
/// [`ProbeError`] when the arguments are bad, the hub is missing or a write fails.
fn lianli_static(args: &[String], out: &mut impl Write) -> Result<(), ProbeError> {
    let colour = colour(args)?;
    let commands = match args.get(3..).unwrap_or_default() {
        [] => ReportKind::Feature,
        [flag, kind] if flag == "--commands" && kind == "output" => ReportKind::Output,
        _ => return Err(ProbeError::Usage),
    };
    let mut device = LIANLI.open()?;
    let mut pacer = Pacer::new(lianli::MIN_REPORT_GAP);
    let mut send = |kind, bytes: &[u8]| {
        pacer.wait();
        device.write(kind, bytes)
    };
    send(
        commands,
        &lianli::lighting_source(lianli::LightingSource::Software),
    )?;
    let fan = lianli::FanColors {
        inner: [colour; lianli::INNER_LEDS],
        outer: [colour; lianli::OUTER_LEDS],
    };
    let frame = lianli::PortFrame {
        fans: [fan; lianli::FANS_PER_PORT],
    };
    for port in lianli::Port::ALL {
        for ring in lianli::FanRing::ALL {
            let colours = lianli::ring_colours(port, ring, &frame);
            send(ReportKind::Output, colours.bytes())?;
            send(commands, &lianli::apply_static(port, ring))?;
        }
    }
    writeln!(
        out,
        "sent {colour:?} to 4 ports, commands as {commands} reports"
    )?;
    Ok(())
}

/// The card `nitro-info` looks for.
const NITRO_NAME: &str = "Sapphire NITRO+ RX 9070 XT";

/// Returns the one present display adapter whose ids are in [`nitro::ID_TABLE`].
///
/// # Errors
///
/// [`ProbeError::NotFound`] when none matches, [`ProbeError::Ambiguous`] when
/// more than one does, else the lookup's error.
fn nitro_adapter() -> Result<MatchedCard, ProbeError> {
    let mut matching: Vec<MatchedCard> = aurion_hal::display_adapters()?
        .adapters
        .into_iter()
        .filter_map(|a| MatchedCard::of(a, &nitro::ID_TABLE))
        .collect();
    match matching.len() {
        1 => matching.pop().ok_or(ProbeError::NotFound(NITRO_NAME)),
        0 => Err(ProbeError::NotFound(NITRO_NAME)),
        count => Err(ProbeError::Ambiguous {
            name: NITRO_NAME,
            count,
        }),
    }
}

/// Reads [`nitro::Register::STATE`] once each, in order, and returns the bytes.
///
/// # Errors
///
/// [`ProbeError::NitroRead`] naming the first register whose read failed; none is retried.
fn nitro_read(i2c: &mut Paced<AdlI2c>) -> Result<[u8; 6], ProbeError> {
    let mut raw = [0_u8; 6];
    for (slot, register) in raw.iter_mut().zip(nitro::Register::STATE) {
        *slot = i2c
            .read_byte(nitro::read_request(register))
            .map_err(|source| ProbeError::NitroRead { register, source })?;
    }
    Ok(raw)
}

/// Prints `raw` register by register, then the parsed state.
///
/// # Errors
///
/// [`ProbeError::NitroState`] when the bytes do not parse, [`ProbeError::Output`] when stdout fails.
fn nitro_show(raw: &[u8], out: &mut impl Write) -> Result<nitro::NitroState, ProbeError> {
    for (register, byte) in nitro::Register::STATE.iter().zip(raw) {
        writeln!(out, "  0x{} {register:?}: {byte:#04x}", register.offset())?;
    }
    let state = nitro::parse_state(raw)?;
    writeln!(out, "  {state:?}")?;
    Ok(state)
}

/// Finds the one matching card, opens its OEM line and prints which adapter it is.
///
/// # Errors
///
/// [`ProbeError`] when the card is missing or ambiguous or ADL will not open.
fn nitro_open(out: &mut impl Write) -> Result<Paced<AdlI2c>, ProbeError> {
    let card = nitro_adapter()?;
    let adapter = card.adapter();
    writeln!(
        out,
        "{NITRO_NAME}: {} on bus {} ({})",
        adapter.ids, adapter.bus.0, adapter.instance_id
    )?;
    let i2c = AdlI2c::open(&card, nitro::ADDRESS)?;
    writeln!(
        out,
        "ADL adapter {}, address {}",
        i2c.index().0,
        nitro::ADDRESS
    )?;
    Ok(Paced::new(i2c, nitro::PACING))
}

/// Reads [`nitro::Register::STATE`] and prints it under `label`, raw bytes first.
///
/// # Errors
///
/// [`ProbeError`] when a read fails or the bytes do not parse.
fn nitro_state(
    i2c: &mut Paced<AdlI2c>,
    label: &str,
    out: &mut impl Write,
) -> Result<nitro::NitroState, ProbeError> {
    writeln!(out, "{label}:")?;
    let raw = nitro_read(i2c)?;
    nitro_show(&raw, out)
}

/// Sends `writes` in order, once each, printing each after it is sent; stops at the first failure.
///
/// # Errors
///
/// [`ProbeError::NitroWrite`] naming the write that failed.
fn nitro_write(
    i2c: &mut Paced<AdlI2c>,
    writes: &[SmbusByteWrite],
    out: &mut impl Write,
) -> Result<(), ProbeError> {
    for &write in writes {
        i2c.send_frame(&[write])
            .map_err(|source| ProbeError::NitroWrite { write, source })?;
        writeln!(out, "  wrote 0x{} <- {:#04x}", write.register, write.value)?;
    }
    Ok(())
}

/// Reads the NITRO+ RX 9070 XT's lighting registers and prints the raw bytes and the parsed state.
///
/// Refuses unless exactly one present display adapter matches
/// [`nitro::ID_TABLE`]. Then sends one SMBus read-byte-data per register of
/// [`nitro::Register::STATE`] to [`nitro::ADDRESS`] on the OEM line, in that
/// order, [`nitro::MIN_TRANSFER_GAP`] apart, with no retry. Writes nothing.
///
/// # Errors
///
/// [`ProbeError`] when the card is missing or ambiguous, ADL fails, a read fails or the bytes do not parse.
fn nitro_info(out: &mut impl Write) -> Result<(), ProbeError> {
    let mut i2c = nitro_open(out)?;
    nitro_state(&mut i2c, "state", out)?;
    Ok(())
}

/// Shows `args`' colour on the NITRO+ RX 9070 XT in custom mode.
///
/// Does what [`nitro_info`] does and prints that state as "before"; when it
/// does not parse, writes nothing. Then sends [`nitro::static_colour`] in
/// order and reads the registers back as "after". Every transfer is
/// [`nitro::MIN_TRANSFER_GAP`] apart, once, with no retry; no save command
/// exists or is sent, and brightness is not written.
///
/// # Errors
///
/// [`ProbeError`] when the arguments are bad, the card is missing or
/// ambiguous, ADL fails, a transfer fails or a state does not parse.
fn nitro_static(args: &[String], out: &mut impl Write) -> Result<(), ProbeError> {
    let colour = colour(args)?;
    let mut i2c = nitro_open(out)?;
    nitro_state(&mut i2c, "before", out)?;
    nitro_write(&mut i2c, &nitro::static_colour(colour), out)?;
    nitro_state(&mut i2c, "after", out)?;
    Ok(())
}

/// Hands the NITRO+ RX 9070 XT back to the hardware effect named `name`.
///
/// Reads and prints the state as [`nitro_static`] does and writes nothing
/// when it does not parse; then sends [`nitro::release`] and reads back.
///
/// # Errors
///
/// [`ProbeError::Usage`] when `name` is not a [`nitro::HardwareEffect`], else as [`nitro_static`].
fn nitro_release(name: &str, out: &mut impl Write) -> Result<(), ProbeError> {
    let effect = nitro::HardwareEffect::ALL
        .into_iter()
        .find(|e| e.name() == name)
        .ok_or(ProbeError::Usage)?;
    let mut i2c = nitro_open(out)?;
    nitro_state(&mut i2c, "before", out)?;
    nitro_write(&mut i2c, &nitro::release(effect), out)?;
    nitro_state(&mut i2c, "after", out)?;
    Ok(())
}

/// Runs the command named on the command line.
///
/// # Errors
///
/// [`ProbeError::Usage`] for an unknown command, else the command's own error.
fn run() -> Result<(), ProbeError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = io::stdout().lock();
    match args.split_first() {
        Some((command, [])) if command == "list" => list(&mut out),
        Some((command, [])) if command == "fusion-info" => fusion_info(&mut out),
        Some((command, rest @ [_, _, _])) if command == "fusion-static" => {
            fusion_static(rest, &mut out)
        }
        Some((command, [])) if command == "fusion-reset" => fusion_reset(&mut out),
        Some((command, rest @ [_, _, _])) if command == "fusion-effect" => {
            fusion_effect(rest, &mut out)
        }
        Some((command, rest)) if command == "lianli-static" => lianli_static(rest, &mut out),
        Some((command, [])) if command == "nitro-info" => nitro_info(&mut out),
        Some((command, rest @ [_, _, _])) if command == "nitro-static" => {
            nitro_static(rest, &mut out)
        }
        Some((command, [effect])) if command == "nitro-release" => nitro_release(effect, &mut out),
        _ => Err(ProbeError::Usage),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let mut err = io::stderr().lock();
            if writeln!(err, "aurion-probe: {error}").is_err() {
                return ExitCode::from(2);
            }
            ExitCode::FAILURE
        }
    }
}
