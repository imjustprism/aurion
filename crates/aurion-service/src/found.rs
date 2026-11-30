//! The devices the service drives: found only through the drivers' id tables, each started on
//! its own thread the way the owner's hardware proved, then driven until the service stops.
//!
//! Nothing is scanned: a HID device is opened only when its vendor, product, usage page and
//! usage match a driver's, and the graphics card only when its four PCI ids match, at its one
//! address. A device that does not start is reported with its fault and gets nothing more.

use aurion_core::{EffectKind, EffectParams, HidId, HidReport, Lighting, ReportKind, Rgb8};
use aurion_drivers::{
    Driver, gigabyte_it57xx as fusion, lianli_ene6k77 as lianli, sapphire_nitro_glow_v3 as nitro,
};
use aurion_hal::link::{Paced, find_hid};
use aurion_hal::pacing::settle;
use aurion_hal::{AdlI2c, DisplayAdapter, HidDevice, HidInfo};
use aurion_proto::{
    Control, Device, DeviceId, DeviceKind, Fault, Hardware, Reach, Topology, Unit, Zone,
};

use crate::device::{Candidate, Seat, drive};
use crate::report;

/// The colour every device starts in: white, the last lighting the owner asked for
/// ("set back everything to white", 2026-11-30).
const START_COLOUR: Rgb8 = Rgb8::new(255, 255, 255);

/// Returns the lighting every device starts with: [`START_COLOUR`], solid, full brightness.
pub(crate) fn start_lighting() -> Lighting {
    Lighting {
        params: EffectParams {
            colour: START_COLOUR,
            ..EffectParams::for_effect(EffectKind::Solid)
        },
        ..Lighting::of(EffectKind::Solid)
    }
}

/// Returns a device `id` lit in [`start_lighting`], one zone of one light per unit in
/// `zones`, each a `unit`.
fn units(id: DeviceId, (name, vendor): (&str, &str), kind: DeviceKind, unit: Unit) -> Device {
    Device::new(
        id,
        name.to_owned(),
        vendor.to_owned(),
        kind,
        Control::Driven(start_lighting()),
    )
    .with_reach(Reach::OneColourPer(unit))
}

/// Returns `bytes` as a feature report.
const fn feature<const N: usize>(bytes: [u8; N]) -> HidReport {
    HidReport::from_array(ReportKind::Feature, bytes)
}

/// Returns the hub found at `info` as device `id`: four ports, one colour each.
fn hub(id: DeviceId, info: HidInfo) -> Candidate {
    let device = (1..=lianli::PORTS).fold(
        units(
            id,
            ("UNI HUB SL-Infinity", "Lian Li"),
            DeviceKind::FanHub,
            Unit::Port,
        )
        .with_hardware(Hardware {
            controller: "ENE 6K77".to_owned(),
            vendor: lianli::VENDOR,
            product: lianli::SL_INFINITY,
        }),
        |device, port| device.with_zone(Zone::new(format!("Port {port}"), Topology::Single)),
    );
    hid_candidate(device, info, start_hub, lianli::Hub)
}

/// Starts the hub behind `link`: hands its lighting to software, as the owner's hub proved.
///
/// # Errors
///
/// [`Fault::NoAnswer`] and its cause when the write fails.
fn start_hub(link: &mut Paced<HidDevice>) -> Result<(), (Fault, String)> {
    link.send_frame(&[lianli::start()])
        .map_err(|why| (Fault::NoAnswer, why.to_string()))
}

/// How a HID device is started before its first frame.
type Start = fn(&mut Paced<HidDevice>) -> Result<(), (Fault, String)>;

/// Returns `device` at `info`, which its thread opens, starts with `start` and drives with
/// `driver` at the driver's pacing.
fn hid_candidate<D>(device: Device, info: HidInfo, start: Start, driver: D) -> Candidate
where
    D: Driver<Packet = HidReport> + Send + 'static,
{
    let open = move |seat: &Seat| {
        let opened = match HidDevice::open(info) {
            Ok(opened) => opened,
            Err(why) => return seat.fail(Fault::NotOpened, &why),
        };
        let mut link = Paced::new(opened, D::PACING);
        if let Err((fault, why)) = start(&mut link) {
            return seat.fail(fault, &why);
        }
        seat.ready();
        drive(seat, driver, link);
    };
    Candidate {
        device,
        open: Box::new(open),
    }
}

/// Starts the board behind `link`: reads its info, then sends the reset and the start the
/// owner's board proved, and waits for the effects to settle.
///
/// # Errors
///
/// The fault and its cause: [`Fault::NoAnswer`] when a transfer fails,
/// [`Fault::UnknownReply`] when the info does not parse, before anything but the info
/// request was sent.
fn start_board(link: &mut Paced<HidDevice>) -> Result<(), (Fault, String)> {
    let silent = |why: aurion_hal::HidError| (Fault::NoAnswer, why.to_string());
    link.send_frame(&[feature(fusion::info_request())])
        .map_err(silent)?;
    let reply = link.read_feature(fusion::REPORT_ID).map_err(silent)?;
    let info = fusion::parse_info(&reply).map_err(|why| (Fault::UnknownReply, why.to_string()))?;
    link.send_frame(&fusion::reset()).map_err(silent)?;
    let mut start = Vec::with_capacity(3);
    fusion::start(&info, &mut start);
    link.send_frame(&start).map_err(silent)?;
    settle(fusion::EFFECT_SWITCH_SETTLE);
    Ok(())
}

/// Returns the board found at `info` as device `id`: three ARGB headers, one colour each.
fn board(id: DeviceId, info: HidInfo) -> Candidate {
    let device = fusion::BOARD_HEADERS.into_iter().zip(1..).fold(
        units(
            id,
            ("RGB Fusion 2", "Gigabyte"),
            DeviceKind::Motherboard,
            Unit::Header,
        )
        .with_hardware(Hardware {
            controller: "ITE IT5711".to_owned(),
            vendor: fusion::VENDOR,
            product: fusion::IT5711,
        }),
        |device, (_, header)| {
            device.with_zone(
                Zone::new(format!("Header {header}"), Topology::Single)
                    .with_label(format!("D_LED{header}")),
            )
        },
    );
    hid_candidate(device, info, start_board, fusion::Board)
}

/// Reads the card's lighting state, one register at a time, once each.
///
/// # Errors
///
/// The fault and its cause: [`Fault::NoAnswer`] when a read fails, [`Fault::UnknownReply`]
/// when the bytes do not form a state Aurion knows.
fn read_card(i2c: &mut AdlI2c) -> Result<nitro::NitroState, (Fault, String)> {
    let raw = nitro::Register::STATE
        .into_iter()
        .map(|register| i2c.read_byte(nitro::read_request(register)))
        .collect::<Result<Vec<u8>, _>>()
        .map_err(|why| (Fault::NoAnswer, why.to_string()))?;
    nitro::parse_state(&raw).map_err(|why| (Fault::UnknownReply, why.to_string()))
}

/// Returns the graphics card `adapter` as device `id`: one colour for the whole card.
///
/// Its ADL session is opened on its own thread, which ADL needs, and its state is read before
/// anything is written; a state that does not parse means nothing is written at all.
fn card(id: DeviceId, adapter: DisplayAdapter) -> Candidate {
    let device = units(
        id,
        ("NITRO+ RX 9070 XT", "Sapphire"),
        DeviceKind::Graphics,
        Unit::Card,
    )
    .with_zone(Zone::new("Card".to_owned(), Topology::Single));
    let open = move |seat: &Seat| {
        let mut i2c = match AdlI2c::open(&adapter, nitro::MIN_TRANSFER_GAP) {
            Ok(i2c) => i2c,
            Err(why) => return seat.fail(Fault::NotOpened, &why),
        };
        let before = match read_card(&mut i2c) {
            Ok(state) => state,
            Err((fault, why)) => return seat.fail(fault, &why),
        };
        seat.ready();
        drive(
            seat,
            nitro::Card::new(before),
            Paced::new(i2c, nitro::PACING),
        );
    };
    Candidate {
        device,
        open: Box::new(open),
    }
}

/// Returns the id of the next device found after `found`, counting from 1.
fn next(found: &[Candidate]) -> DeviceId {
    DeviceId::new(
        u32::try_from(found.len())
            .unwrap_or(u32::MAX)
            .saturating_add(1),
    )
}

/// Adds to `found` each HID interface that is `id`'s, made into a device by `make`.
fn found_hid(found: &mut Vec<Candidate>, id: HidId, make: fn(DeviceId, HidInfo) -> Candidate) {
    match find_hid(id) {
        Ok(infos) => {
            for info in infos {
                found.push(make(next(found), info));
            }
        }
        Err(why) => report(&format!("listing HID devices failed: {why}")),
    }
}

/// Returns every device in the drivers' id tables, numbered from 1 in the order found: hubs,
/// boards, then cards. A lookup that fails is reported and finds nothing.
pub(crate) fn discover() -> Vec<Candidate> {
    let mut found = Vec::new();
    found_hid(&mut found, lianli::HID, hub);
    found_hid(&mut found, fusion::HID, board);
    match aurion_hal::display_adapters() {
        Ok(list) => {
            let cards = list
                .adapters
                .into_iter()
                .filter(|adapter| nitro::ID_TABLE.contains(&adapter.ids));
            for adapter in cards {
                found.push(card(next(&found), adapter));
            }
        }
        Err(why) => report(&format!("listing display adapters failed: {why}")),
    }
    found
}
