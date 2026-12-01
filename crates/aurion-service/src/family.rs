//! The device families the service drives: how each is found, named and numbered, and how each
//! starts, in the order the owner's hardware proved; `aurion-probe` calls these same functions.
//!
//! Nothing is scanned: a HID device is opened only when its vendor, product, usage page and
//! usage match a driver's, and the graphics card only when its four PCI ids match, at its one
//! address. A device is numbered from its own identity (its HID interface path, or its PCI
//! instance id), so its id is the same on every run whatever else is plugged in. A device that
//! another service claims is listed and never opened.

use std::collections::HashSet;

use aurion_core::{EffectKind, EffectParams, HidReport, Lighting, Pacing, ReportKind, Rgb8};
use aurion_drivers::{
    Driver, gigabyte_it57xx as fusion, lianli_ene6k77 as lianli, sapphire_nitro_glow_v3 as nitro,
};
use aurion_hal::link::Paced;
use aurion_hal::{AdlI2c, GpuError, HidDevice, HidError, HidInfo, MatchedCard};
use aurion_proto::{
    Control, Device, DeviceId, DeviceKind, Fault, Hardware, Reach, Topology, Unit, Zone,
};

use crate::device::{Seat, drive};
use crate::fleet::Found;
use crate::{Claim, Touched, Unstarted, report};

/// The colour every device starts in: white, the last lighting the owner asked for
/// ("set back everything to white", 2026-11-30).
const START_COLOUR: Rgb8 = Rgb8::new(255, 255, 255);

/// Returns the lighting every device starts with: [`START_COLOUR`], solid, full brightness.
fn start_lighting() -> Lighting {
    Lighting {
        params: EffectParams {
            colour: START_COLOUR,
            ..EffectParams::for_effect(EffectKind::Solid)
        },
        ..Lighting::of(EffectKind::Solid)
    }
}

/// Returns the id of the device whose identity is `identity`: its 32-bit FNV-1a hash, case
/// ignored, so the same device has the same id on every run.
#[must_use]
pub fn stable_id(identity: &str) -> DeviceId {
    let hash = identity
        .to_lowercase()
        .bytes()
        .fold(0x811C_9DC5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
    DeviceId::new(hash)
}

/// Returns the id of the HID device at `info`, from its interface path.
#[must_use]
pub fn hid_id(info: &HidInfo) -> DeviceId {
    stable_id(&format!("hid {}", info.path))
}

/// Returns the id of the graphics card `card`, from its PCI instance id.
#[must_use]
pub fn card_id(card: &MatchedCard) -> DeviceId {
    stable_id(&format!("pci {}", card.adapter().instance_id))
}

/// Returns why a start failed at a write: the device may have changed.
fn written(why: &HidError) -> Unstarted {
    Unstarted {
        fault: Fault::WriteFailed,
        cause: why.to_string(),
        touched: Touched::Written,
    }
}

/// Returns why a start failed at a read: nothing that changes the device was sent.
fn unanswered(why: &dyn std::fmt::Display) -> Unstarted {
    Unstarted {
        fault: Fault::NoAnswer,
        cause: why.to_string(),
        touched: Touched::Nothing,
    }
}

/// Returns `bytes` as a feature report.
const fn feature<const N: usize>(bytes: [u8; N]) -> HidReport {
    HidReport::from_array(ReportKind::Feature, bytes)
}

/// Returns a device `id` lit in [`start_lighting`], one zone of one light per unit, each a
/// `unit`, the zones named by `zones`.
fn units(
    id: DeviceId,
    (name, vendor, kind): (&str, &str, DeviceKind),
    unit: Unit,
    zones: impl IntoIterator<Item = Zone>,
) -> Device {
    zones.into_iter().fold(
        Device::new(
            id,
            name.to_owned(),
            vendor.to_owned(),
            kind,
            Control::Driven(start_lighting()),
        )
        .with_reach(Reach::OneColourPer(unit)),
        Device::with_zone,
    )
}

/// Returns the hub `id`: one zone per port of [`lianli::Hub`].
fn hub_device(id: DeviceId) -> Device {
    let ports =
        (1..=lianli::Hub::UNITS).map(|port| Zone::new(format!("Port {port}"), Topology::Single));
    units(
        id,
        ("UNI HUB SL-Infinity", "Lian Li", DeviceKind::FanHub),
        Unit::Port,
        ports,
    )
    .with_hardware(Hardware {
        controller: "ENE 6K77".to_owned(),
        vendor: lianli::VENDOR,
        product: lianli::SL_INFINITY,
    })
}

/// Whether a board's headers are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Headers {
    /// Its controller was checked: the owner's, whose headers are known.
    Known,
    /// Its controller was not checked, or is another.
    Unknown,
}

/// Returns the board `id`: one zone per header of [`fusion::Board`] when its `headers` are
/// known, else none.
fn board_device(id: DeviceId, headers: Headers) -> Device {
    let count = match headers {
        Headers::Known => fusion::Board::UNITS,
        Headers::Unknown => 0,
    };
    let zones = fusion::BOARD_HEADERS
        .into_iter()
        .take(count)
        .zip(1..)
        .map(|(header, at)| {
            Zone::new(format!("Header {at}"), Topology::Single)
                .with_label(header.label().to_owned())
        });
    units(
        id,
        ("RGB Fusion 2", "Gigabyte", DeviceKind::Motherboard),
        Unit::Header,
        zones,
    )
    .with_hardware(Hardware {
        controller: "ITE IT5711".to_owned(),
        vendor: fusion::VENDOR,
        product: fusion::IT5711,
    })
}

/// Returns what a user should know of the card's colours: its white balance is provisional.
#[must_use]
pub fn card_caveat() -> String {
    let balance = nitro::WHITE_BALANCE;
    format!(
        "colours are scaled by a provisional white balance ({}, {}, {} of 255 for red, green, \
         blue), so reds and greens show dim",
        balance.red, balance.green, balance.blue
    )
}

/// Returns the card `id`: one zone for the whole card.
fn card_device(id: DeviceId) -> Device {
    let zones = (1..=nitro::Card::UNITS).map(|_| Zone::new("Card".to_owned(), Topology::Single));
    units(
        id,
        ("NITRO+ RX 9070 XT", "Sapphire", DeviceKind::Graphics),
        Unit::Card,
        zones,
    )
    .with_caveat(card_caveat())
}

/// Opens the HID device at `info` for writing, held to `pacing`.
///
/// # Errors
///
/// The [`HidError`] when the system will not open it, for example because another program
/// holds it.
pub fn open_hid(info: HidInfo, pacing: Pacing) -> Result<Paced<HidDevice>, HidError> {
    HidDevice::open(info).map(|device| Paced::new(device, pacing))
}

/// Opens the card `card`'s I2C line for its one address, held to its driver's pacing; sends
/// nothing.
///
/// # Errors
///
/// The [`GpuError`] when ADL will not open or has no adapter for the card.
pub fn open_card(card: &MatchedCard) -> Result<Paced<AdlI2c>, GpuError> {
    AdlI2c::open(card, nitro::ADDRESS).map(|i2c| Paced::new(i2c, nitro::PACING))
}

/// Starts the hub behind `link`: hands its lighting to software, as the owner's hub proved.
///
/// # Errors
///
/// [`Fault::WriteFailed`] and its cause when the write fails.
pub fn start_hub(link: &mut Paced<HidDevice>) -> Result<(), Unstarted> {
    link.send_frame(&[lianli::start()])
        .map_err(|why| written(&why))
}

/// Reads the board's info reply: the request `CC 60 00`, then a feature read; a request that
/// only reads, so nothing changes on the board.
///
/// # Errors
///
/// [`Fault::NoAnswer`] when the request or the read fails, [`Fault::UnknownReply`] when the
/// reply does not parse.
pub fn read_board(link: &mut Paced<HidDevice>) -> Result<fusion::DeviceInfo, Unstarted> {
    link.send_frame(&[feature(fusion::info_request())])
        .map_err(|why| unanswered(&why))?;
    let reply = link
        .read_feature(fusion::REPORT_ID)
        .map_err(|why| unanswered(&why))?;
    fusion::parse_info(&reply).map_err(|why| Unstarted {
        fault: Fault::UnknownReply,
        cause: why.to_string(),
        touched: Touched::Nothing,
    })
}

/// Checks that `info` names the owner's controller, the one whose headers are known.
///
/// # Errors
///
/// [`Fault::UnknownReply`] naming what the controller called itself.
pub fn check_board(info: &fusion::DeviceInfo) -> Result<(), Unstarted> {
    if info.name == fusion::OWNER_CONTROLLER {
        return Ok(());
    }
    Err(Unstarted {
        fault: Fault::UnknownReply,
        cause: format!(
            "the controller calls itself {:?}, not {:?}, so its headers are not known",
            info.name,
            fusion::OWNER_CONTROLLER
        ),
        touched: Touched::Nothing,
    })
}

/// Starts the board behind `link`, whose info was read and checked, in the proven order.
///
/// The order the owner's board proved: the controller reset (`aurion-probe fusion-reset`), then
/// what `aurion-probe fusion-effect` sent: the info request and read again, `LampArray` off
/// when the info says the firmware takes it, beat off, built-in effects on, and the settle the
/// transport waits out.
///
/// The first info read, before the reset, only checks which controller this is, so nothing is
/// sent to a controller whose headers are not known.
///
/// # Errors
///
/// [`Fault::WriteFailed`] when a write fails, [`Fault::UnknownReply`] when the second info
/// reply does not parse or names another controller; the board may have changed.
pub fn start_board(link: &mut Paced<HidDevice>) -> Result<(), Unstarted> {
    link.send_frame(&fusion::reset())
        .map_err(|why| written(&why))?;
    let again = read_board(link).and_then(|again| check_board(&again).map(|()| again));
    let again = again.map_err(|unstarted| Unstarted {
        touched: Touched::Written,
        ..unstarted
    })?;
    let mut start = Vec::with_capacity(3);
    fusion::start(&again, &mut start);
    link.send_frame(&start).map_err(|why| written(&why))
}

/// Reads the card's lighting state, one register at a time, once each, its gap apart.
///
/// # Errors
///
/// [`Fault::NoAnswer`] when a read fails, [`Fault::UnknownReply`] when the bytes do not form a
/// state Aurion knows; nothing is written either way.
pub fn read_card(link: &mut Paced<AdlI2c>) -> Result<nitro::NitroState, Unstarted> {
    let raw = nitro::Register::STATE
        .into_iter()
        .map(|register| link.read_byte(nitro::read_request(register)))
        .collect::<Result<Vec<u8>, _>>()
        .map_err(|why| unanswered(&why))?;
    nitro::parse_state(&raw).map_err(|why| Unstarted {
        fault: Fault::UnknownReply,
        cause: why.to_string(),
        touched: Touched::Nothing,
    })
}

/// Returns the hub at `info` as found: its thread opens it, starts it and drives it.
fn hub(id: DeviceId, info: HidInfo) -> Found {
    let open = move |seat: &Seat| match open_hid(info, lianli::PACING) {
        Ok(link) => drive(seat, (lianli::Hub, link), start_hub),
        Err(why) => seat.untouched(Fault::NotOpened, &why),
    };
    Found {
        device: hub_device(id),
        open: Some(Box::new(open)),
        fault: None,
        rate: lianli::Hub::PACING.max_rate,
    }
}

/// Returns the board at `info` as found, after reading and checking its info on this thread;
/// a board that does not open or answer, or is not the owner's controller, is listed with its
/// fault and no headers.
fn board(id: DeviceId, info: HidInfo) -> Found {
    let unchecked = |unstarted: Unstarted| Found {
        device: board_device(id, Headers::Unknown),
        open: None,
        fault: Some((unstarted.fault, unstarted.cause)),
        rate: fusion::Board::PACING.max_rate,
    };
    let mut link = match open_hid(info, fusion::PACING) {
        Ok(link) => link,
        Err(why) => {
            return unchecked(Unstarted {
                fault: Fault::NotOpened,
                cause: why.to_string(),
                touched: Touched::Nothing,
            });
        }
    };
    let checked = read_board(&mut link).and_then(|read| check_board(&read).map(|()| read));
    if let Err(unstarted) = checked {
        return unchecked(unstarted);
    }
    let open = move |seat: &Seat| drive(seat, (fusion::Board, link), start_board);
    Found {
        device: board_device(id, Headers::Known),
        open: Some(Box::new(open)),
        fault: None,
        rate: fusion::Board::PACING.max_rate,
    }
}

/// Returns the graphics card `card` as found: its thread opens ADL, which needs its own
/// thread, reads the card's state before anything is written, and drives it.
fn card(id: DeviceId, card: MatchedCard) -> Found {
    let open = move |seat: &Seat| {
        let mut link = match open_card(&card) {
            Ok(link) => link,
            Err(why) => return seat.untouched(Fault::NotOpened, &why),
        };
        match read_card(&mut link) {
            Ok(before) => drive(seat, (nitro::Card::new(before), link), |_| Ok(())),
            Err(unstarted) => seat.untouched(unstarted.fault, &unstarted.cause),
        }
    };
    Found {
        device: card_device(id),
        open: Some(Box::new(open)),
        fault: None,
        rate: nitro::Card::PACING.max_rate,
    }
}

/// Returns `found` as a device another service drives: listed, never opened.
fn claimed_elsewhere(found: Found) -> Found {
    Found {
        open: None,
        fault: Some((
            Fault::AlreadyDriven,
            "another Aurion service holds the device claim".to_owned(),
        )),
        ..found
    }
}

/// Returns every device in the drivers' id tables that `needs_start` asks for, each id once;
/// while another service holds the `claim`, each is listed as driven by it and none is opened.
///
/// HID interfaces are listed once for every family. A lookup that fails is reported and finds
/// nothing; a second device with an id already found is reported and left out.
pub(crate) fn discover(claim: Claim, needs_start: impl Fn(DeviceId) -> bool) -> Vec<Found> {
    let claimed = claim == Claim::Held;
    let interfaces = match aurion_hal::enumerate() {
        Ok(listed) => listed.devices,
        Err(why) => {
            report(&format!("listing HID devices failed: {why}"));
            Vec::new()
        }
    };
    let cards = match aurion_hal::display_adapters() {
        Ok(list) => list.adapters,
        Err(why) => {
            report(&format!("listing display adapters failed: {why}"));
            Vec::new()
        }
    };
    let mut seen = HashSet::new();
    let mut fresh = |id: DeviceId| {
        let first = seen.insert(id);
        if !first {
            report(&format!(
                "two devices share id {}; the second is left out",
                id.get()
            ));
        }
        first && needs_start(id)
    };
    let mut found = Vec::new();
    for info in interfaces {
        let id = hid_id(&info);
        let make = if info.is(lianli::HID) {
            hub
        } else if info.is(fusion::HID) {
            if !claimed {
                if fresh(id) {
                    found.push(claimed_elsewhere(Found {
                        device: board_device(id, Headers::Unknown),
                        open: None,
                        fault: None,
                        rate: fusion::Board::PACING.max_rate,
                    }));
                }
                continue;
            }
            board
        } else {
            continue;
        };
        if fresh(id) {
            let each = make(id, info);
            found.push(if claimed {
                each
            } else {
                claimed_elsewhere(each)
            });
        }
    }
    for matched in cards
        .into_iter()
        .filter_map(|adapter| MatchedCard::of(adapter, &nitro::ID_TABLE))
    {
        let id = card_id(&matched);
        if fresh(id) {
            let each = card(id, matched);
            found.push(if claimed {
                each
            } else {
                claimed_elsewhere(each)
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that an id comes from the identity alone, case ignored, written out: the same
    /// board has the same id whether or not a hub was found before it, and two identities get
    /// two ids.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn ids_come_from_the_device_alone() {
        assert_eq!(stable_id(""), DeviceId::new(0x811C_9DC5));
        assert_eq!(stable_id("a"), DeviceId::new(0xE40C_292C));
        let board = r"hid \\?\HID#VID_048D&PID_5711&COL01#7&1&0&0000";
        let hub = r"hid \\?\HID#VID_0CF2&PID_A102&MI_01#8&2&0&0000";
        let alone: Vec<DeviceId> = [board].map(stable_id).to_vec();
        let after_a_hub: Vec<DeviceId> = [hub, board].map(stable_id).to_vec();
        assert_eq!(alone[0], after_a_hub[1]);
        assert_ne!(after_a_hub[0], after_a_hub[1]);
        assert_eq!(stable_id(&board.to_uppercase()), stable_id(board));
    }

    /// Checks the zones each device is listed with, built from its driver's units: four ports,
    /// three labelled headers only for a checked controller, one card with its caveat.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn zones_come_from_the_drivers_units() {
        let id = DeviceId::new(7);
        let names = |device: &Device| -> Vec<(String, Option<String>)> {
            device
                .zones()
                .iter()
                .map(|zone| (zone.name().to_owned(), zone.label().map(str::to_owned)))
                .collect()
        };
        assert_eq!(hub_device(id).zones().len(), 4);
        assert_eq!(
            names(&board_device(id, Headers::Known)),
            [
                ("Header 1".to_owned(), Some("D_LED1".to_owned())),
                ("Header 2".to_owned(), Some("D_LED2".to_owned())),
                ("Header 3".to_owned(), Some("D_LED3".to_owned())),
            ]
        );
        assert_eq!(board_device(id, Headers::Unknown).zones().len(), 0);
        let card = card_device(id);
        assert_eq!(card.zones().len(), 1);
        assert!(
            card.caveat
                .as_deref()
                .is_some_and(|said| said.contains("15, 25, 255"))
        );
    }

    /// Checks that only the owner's controller is given headers.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_the_owners_controller_is_checked() {
        let mut reply = [0_u8; fusion::REPORT_LEN];
        reply[0] = 0xCC;
        let name = fusion::OWNER_CONTROLLER.as_bytes();
        reply[12..12 + name.len()].copy_from_slice(name);
        let info = fusion::parse_info(&reply).unwrap();
        assert!(check_board(&info).is_ok());
        reply[12] = b'X';
        let other = fusion::parse_info(&reply).unwrap();
        let refused = check_board(&other).unwrap_err();
        assert_eq!(
            (refused.fault, refused.touched),
            (Fault::UnknownReply, Touched::Nothing)
        );
    }
}
