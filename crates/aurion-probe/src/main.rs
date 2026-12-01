//! M0 hardware spike: lists HID interfaces, reads the targets' state and shows a static colour,
//! through the very functions and drivers the service uses, so it proves the service's bytes.
//!
//! `aurion-probe list` prints every HID interface with its ids, usage and report lengths.
//! `fusion-info` reads the Gigabyte IT5711's info reply. `fusion-reset` sends the controller
//! reset. `fusion-effect R G B` starts the board as the service does (info read and check,
//! reset, info again, start) and shows one colour on `D_LED1` to `D_LED3` with the service's
//! board driver. `fusion-static R G B` tries direct colours, which the service does not use.
//! `lianli-static R G B` starts the SL-Infinity as the service does and shows one colour on every
//! port with the service's hub driver. `nitro-info` reads the NITRO+ RX 9070 XT's lighting
//! registers and writes nothing; `nitro-static R G B` shows one colour on it with the service's
//! card driver, white balance included; `nitro-release EFFECT` hands it back to one of its own
//! effects. Every report or transfer is printed as sent; all stay in volatile state, and no
//! save command is ever sent.

use std::io::{self, Write};
use std::process::ExitCode;

use aurion_core::{HidId, HidReport, ReportKind, Rgb8, SmbusByteWrite};
use aurion_drivers::{
    Driver, Encoder, FrameError, UnitColours, gigabyte_it57xx as fusion, lianli_ene6k77 as lianli,
    sapphire_nitro_glow_v3 as nitro,
};
use aurion_hal::link::{Link, Paced};
use aurion_hal::{AdlI2c, GpuError, HidDevice, HidError, HidInfo, MatchedCard};
use aurion_service::Unstarted;
use aurion_service::family::{
    check_board, open_card, open_hid, read_board, read_card, start_board, start_hub,
};
use thiserror::Error;

/// The usage line printed for a command line Aurion does not understand.
const USAGE_TEXT: &str = "usage: aurion-probe <list | fusion-info | fusion-reset | fusion-effect R G B | fusion-static R G B | lianli-static R G B | nitro-info | nitro-static R G B | nitro-release <rainbow|runway|colour-cycle|serial|sapphire-blue|off>>";

/// LEDs `fusion-static` lights on each IT5711 header.
const FUSION_LEDS: usize = 64;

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
    #[error("no {0} found")]
    NotFound(&'static str),
    /// More than one present device matches.
    #[error("{count} {name} found; refusing to pick one")]
    Ambiguous {
        /// The device looked for.
        name: &'static str,
        /// Devices that matched.
        count: usize,
    },
    /// The device did not start as the service starts it.
    #[error(transparent)]
    Start(#[from] Unstarted),
    /// A frame did not fit the driver.
    #[error(transparent)]
    Frame(#[from] FrameError),
    /// The IT5711's reply did not parse.
    #[error(transparent)]
    Info(#[from] fusion::InfoError),
    /// The IT5711's direct colours could not be encoded.
    #[error(transparent)]
    Direct(#[from] fusion::DirectError),
    /// A display adapter lookup or GPU I2C call failed.
    #[error(transparent)]
    Gpu(#[from] GpuError),
}

/// Returns the one present item of `found`, called `name` in messages.
///
/// # Errors
///
/// [`ProbeError::NotFound`] for none, [`ProbeError::Ambiguous`] for several.
fn one<T>(mut found: Vec<T>, name: &'static str) -> Result<T, ProbeError> {
    match found.len() {
        1 => found.pop().ok_or(ProbeError::NotFound(name)),
        0 => Err(ProbeError::NotFound(name)),
        count => Err(ProbeError::Ambiguous { name, count }),
    }
}

/// Opens the one HID interface that is `id`'s, called `name`, held to driver `D`'s pacing.
///
/// # Errors
///
/// [`ProbeError`] when none or several match, or it does not open.
fn open_one<D: Driver>(id: HidId, name: &'static str) -> Result<Paced<HidDevice>, ProbeError> {
    let mut found = aurion_hal::enumerate()?.devices;
    found.retain(|info| info.is(id));
    Ok(open_hid(one(found, name)?, D::PACING)?)
}

/// Prints every HID interface, then how many refused a query.
///
/// # Errors
///
/// [`ProbeError`] when listing fails or stdout cannot be written.
fn list(out: &mut impl Write) -> Result<(), ProbeError> {
    let found = aurion_hal::enumerate()?;
    writeln!(out, "# vid:pid  page:usage  in/out/feature  product")?;
    let tag = |info: &HidInfo| {
        if info.is(lianli::HID) {
            "Lian Li SL-Infinity control"
        } else if info.is(fusion::HID) {
            "Gigabyte IT5711 control"
        } else {
            ""
        }
    };
    for d in &found.devices {
        let l = d.lengths;
        let name = d.product_name.as_deref().unwrap_or("-");
        writeln!(
            out,
            "{}:{}  {}:{}  {}/{}/{}  {name}  {}",
            d.vendor,
            d.product,
            d.usage_page,
            d.usage,
            l.input,
            l.output,
            l.feature,
            tag(d),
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

/// Parses the `R G B` colour of `args`.
///
/// # Errors
///
/// [`ProbeError::Usage`] when a channel is missing, [`ProbeError::BadChannel`] when one is not
/// 0 to 255.
fn colour(args: &[String]) -> Result<Rgb8, ProbeError> {
    let channel = |arg: Option<&String>| {
        let text = arg.ok_or(ProbeError::Usage)?;
        text.parse()
            .map_err(|_| ProbeError::BadChannel(text.clone()))
    };
    Ok(Rgb8::new(
        channel(args.first())?,
        channel(args.get(1))?,
        channel(args.get(2))?,
    ))
}

/// Prints `reports` as hex, one line each.
///
/// # Errors
///
/// [`ProbeError::Output`] when stdout fails.
fn show(reports: &[HidReport], out: &mut impl Write) -> Result<(), ProbeError> {
    for report in reports {
        write!(out, "{} report", report.kind())?;
        for byte in report.bytes() {
            write!(out, " {byte:02X}")?;
        }
        writeln!(out)?;
    }
    Ok(())
}

/// Encodes `colour` on every unit of `driver`, prints the packets with `print`, then sends
/// them over `link` as one frame.
///
/// # Errors
///
/// [`ProbeError`] when the frame does not fit, stdout fails or a transfer fails.
fn show_colour<D, L>(
    driver: D,
    link: &mut Paced<L>,
    colour: Rgb8,
    print: impl FnOnce(&[D::Packet]) -> Result<(), ProbeError>,
) -> Result<(), ProbeError>
where
    D: Driver,
    L: Link<Packet = D::Packet>,
    ProbeError: From<L::Error>,
{
    let frame = UnitColours::new(&vec![colour; D::UNITS]).ok_or(FrameError::WrongUnits {
        expected: D::UNITS,
        got: 0,
    })?;
    let mut encoder = Encoder::new(driver);
    if let Some(pending) = encoder.encode(&frame)? {
        print(pending.packets())?;
        link.send_frame(pending.packets())?;
        pending.commit();
    }
    Ok(())
}

/// Reads and prints the IT5711's info reply, the colour order of each calibration word, and
/// whether it is the owner's controller.
///
/// # Errors
///
/// [`ProbeError`] when the controller is missing, a transfer fails or the reply does not parse.
fn fusion_info(out: &mut impl Write) -> Result<(), ProbeError> {
    let mut link = open_one::<fusion::Board>(fusion::HID, "IT5711")?;
    let info = read_board(&mut link)?;
    writeln!(out, "{info:#x?}")?;
    for (strip, word) in info.calibration.iter().enumerate() {
        let order = fusion::ColourOrder::from_calibration(*word);
        writeln!(out, "calibration {strip}: {:#010x} -> {order:?}", word.0)?;
    }
    let known = check_board(&info).map_or("not the owner's; no headers known", |()| "the owner's");
    writeln!(out, "controller: {known}")?;
    Ok(())
}

/// Sends the IT5711 controller reset and prints each report.
///
/// # Errors
///
/// [`ProbeError`] when the controller is missing, a write fails or stdout fails.
fn fusion_reset(out: &mut impl Write) -> Result<(), ProbeError> {
    let mut link = open_one::<fusion::Board>(fusion::HID, "IT5711")?;
    let reset = fusion::reset();
    show(&reset, out)?;
    link.send_frame(&reset)?;
    Ok(())
}

/// Starts the IT5711 as the service does and shows `args`' colour on its headers with the
/// service's board driver.
///
/// # Errors
///
/// [`ProbeError`] when the arguments are bad, the controller is missing, is not the owner's,
/// a transfer fails or a reply does not parse.
fn fusion_effect(args: &[String], out: &mut impl Write) -> Result<(), ProbeError> {
    let colour = colour(args)?;
    let mut link = open_one::<fusion::Board>(fusion::HID, "IT5711")?;
    check_board(&read_board(&mut link)?)?;
    start_board(&mut link)?;
    show_colour(fusion::Board, &mut link, colour, |reports| {
        show(reports, out)
    })
}

/// Returns `bytes` as a feature report, or none when it does not fit one.
fn feature(bytes: &[u8]) -> Option<HidReport> {
    HidReport::new(ReportKind::Feature, bytes)
}

/// Shows `args`' colour on the first [`FUSION_LEDS`] LEDs of every IT5711 header in direct
/// mode, which the service does not use: direct colours did not show on the owner's board.
///
/// Reads the info and calibration replies, turns `LampArray`, beat mode and the built-in
/// effects off (the transport waits out the switch), sets every header's LED-count bucket,
/// then sends each header's direct colours in the order its own calibration word gives; a
/// header whose word is unreadable is skipped. One apply ends the update.
///
/// # Errors
///
/// [`ProbeError`] when the arguments are bad, the controller is missing, a transfer fails or a
/// reply does not parse.
fn fusion_static(args: &[String], out: &mut impl Write) -> Result<(), ProbeError> {
    let colour = colour(args)?;
    let bucket = fusion::LedBucket::for_leds(FUSION_LEDS)
        .ok_or(fusion::DirectError::TooManyLeds { count: FUSION_LEDS })?;
    let mut link = open_one::<fusion::Board>(fusion::HID, "IT5711")?;
    let info = read_board(&mut link)?;
    let request: Vec<HidReport> = feature(&fusion::calibration_request())
        .into_iter()
        .collect();
    link.send_frame(&request)?;
    let strips = fusion::parse_calibration(&info, &link.read_feature(fusion::REPORT_ID)?)?;
    let mut setup: Vec<HidReport> = Vec::with_capacity(4);
    if info.support_flags & fusion::SUPPORTS_LAMP_ARRAY != 0 {
        setup.extend(feature(&fusion::lamp_array_off()));
    }
    setup.extend(feature(&fusion::beat_off()));
    setup.extend(feature(&fusion::led_counts([bucket; 4])));
    let effects_off = fusion::builtin_effects_off(&fusion::Header::ALL);
    setup.extend(feature(&effects_off).map(|off| off.with_settle(fusion::EFFECT_SWITCH_SETTLE)));
    show(&setup, out)?;
    link.send_frame(&setup)?;
    let colours = [colour; FUSION_LEDS];
    let mut direct = Vec::with_capacity(FUSION_LEDS.div_ceil(fusion::LEDS_PER_PACKET));
    for header in fusion::Header::ALL {
        let Some(order) = strips.order(header.strip()) else {
            writeln!(out, "{header:?}: calibration unreadable, skipped")?;
            continue;
        };
        fusion::direct_colours(header, &colours, order, &mut direct)?;
        let reports: Vec<HidReport> = direct.iter().filter_map(|bytes| feature(bytes)).collect();
        link.send_frame(&reports)?;
        writeln!(
            out,
            "{header:?}: sent {colour:?} in {} reports",
            reports.len()
        )?;
    }
    let apply: Vec<HidReport> = feature(&fusion::apply_direct()).into_iter().collect();
    show(&apply, out)?;
    link.send_frame(&apply)?;
    Ok(())
}

/// Starts the SL-Infinity as the service does and shows `args`' colour on every port with the
/// service's hub driver.
///
/// # Errors
///
/// [`ProbeError`] when the arguments are bad, the hub is missing or a write fails.
fn lianli_static(args: &[String], out: &mut impl Write) -> Result<(), ProbeError> {
    let colour = colour(args)?;
    let mut link = open_one::<lianli::Hub>(lianli::HID, "SL-Infinity")?;
    show(&[lianli::start()], out)?;
    start_hub(&mut link)?;
    show_colour(lianli::Hub, &mut link, colour, |reports| show(reports, out))
}

/// Prints `writes` as register and value, one line each.
///
/// # Errors
///
/// [`ProbeError::Output`] when stdout fails.
fn show_writes(writes: &[SmbusByteWrite], out: &mut impl Write) -> Result<(), ProbeError> {
    for write in writes {
        writeln!(out, "write 0x{} <- {:#04x}", write.register, write.value)?;
    }
    Ok(())
}

/// Opens the one card in the driver's id table as the service does, and prints which it is.
///
/// # Errors
///
/// [`ProbeError`] when the card is missing or ambiguous or ADL will not open.
fn nitro_open(out: &mut impl Write) -> Result<Paced<AdlI2c>, ProbeError> {
    let cards: Vec<MatchedCard> = aurion_hal::display_adapters()?
        .adapters
        .into_iter()
        .filter_map(|adapter| MatchedCard::of(adapter, &nitro::ID_TABLE))
        .collect();
    let card = one(cards, "NITRO+ RX 9070 XT")?;
    let adapter = card.adapter();
    writeln!(
        out,
        "{}: bus {} ({}), address {}",
        adapter.ids,
        adapter.bus.0,
        adapter.instance_id,
        nitro::ADDRESS
    )?;
    Ok(open_card(&card)?)
}

/// Reads the card's state as the service does and prints it under `label`.
///
/// # Errors
///
/// [`ProbeError`] when a read fails or the bytes do not parse.
fn nitro_state(
    link: &mut Paced<AdlI2c>,
    label: &str,
    out: &mut impl Write,
) -> Result<nitro::NitroState, ProbeError> {
    let state = read_card(link)?;
    writeln!(out, "{label}: {state:?}")?;
    Ok(state)
}

/// Reads and prints the card's lighting state; writes nothing.
///
/// # Errors
///
/// [`ProbeError`] when the card is missing, ADL fails, a read fails or the bytes do not parse.
fn nitro_info(out: &mut impl Write) -> Result<(), ProbeError> {
    let mut link = nitro_open(out)?;
    nitro_state(&mut link, "state", out)?;
    Ok(())
}

/// Shows `args`' colour on the card with the service's card driver, white balance included,
/// after reading its state; reads it again after.
///
/// # Errors
///
/// [`ProbeError`] when the arguments are bad, the card is missing, ADL fails, a transfer fails
/// or a state does not parse.
fn nitro_static(args: &[String], out: &mut impl Write) -> Result<(), ProbeError> {
    let colour = colour(args)?;
    let mut link = nitro_open(out)?;
    let before = nitro_state(&mut link, "before", out)?;
    show_colour(nitro::Card::new(before), &mut link, colour, |writes| {
        show_writes(writes, out)
    })?;
    nitro_state(&mut link, "after", out)?;
    Ok(())
}

/// Hands the card back to the hardware effect named `name`, after reading its state.
///
/// # Errors
///
/// [`ProbeError::Usage`] when `name` is not an effect, else as [`nitro_static`].
fn nitro_release(name: &str, out: &mut impl Write) -> Result<(), ProbeError> {
    let effect = nitro::HardwareEffect::ALL
        .into_iter()
        .find(|e| e.name() == name)
        .ok_or(ProbeError::Usage)?;
    let mut link = nitro_open(out)?;
    nitro_state(&mut link, "before", out)?;
    let writes = nitro::release(effect);
    show_writes(&writes, out)?;
    link.send_frame(&writes)?;
    nitro_state(&mut link, "after", out)?;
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
        Some((command, [])) if command == "fusion-reset" => fusion_reset(&mut out),
        Some((command, rest @ [_, _, _])) if command == "fusion-effect" => {
            fusion_effect(rest, &mut out)
        }
        Some((command, rest @ [_, _, _])) if command == "fusion-static" => {
            fusion_static(rest, &mut out)
        }
        Some((command, rest @ [_, _, _])) if command == "lianli-static" => {
            lianli_static(rest, &mut out)
        }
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
