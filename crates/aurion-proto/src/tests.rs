//! The device model's own checks: zones, strips, ids, places, faults.

use super::*;

/// Returns a driven device with id `id` and no zones.
fn bare(id: u32) -> Device {
    Device::new(
        DeviceId::new(id),
        "Board".to_owned(),
        "Test".to_owned(),
        DeviceKind::Motherboard,
        Control::Driven(Lighting::of(aurion_core::EffectKind::Solid)),
    )
}

/// Returns a driven device with id `id` and one strip of `leds` LEDs on a 1024 header.
///
/// # Panics
///
/// When `leds` is above 1024.
fn device(id: u32, leds: u16) -> Device {
    let length = StripLength::unset(LedCount::clamped(1024))
        .with_count(LedCount::clamped(leds))
        .unwrap();
    bare(id).with_zone(Zone::new("Header".to_owned(), Topology::Strip(length)))
}

/// Returns a device with two unset strips on headers of at most 10 and 20 LEDs, then a
/// single zone.
fn unset_board() -> Device {
    bare(4)
        .with_zone(Zone::new(
            "Header 1".to_owned(),
            Topology::Strip(StripLength::unset(LedCount::clamped(10))),
        ))
        .with_zone(Zone::new(
            "Header 2".to_owned(),
            Topology::Strip(StripLength::unset(LedCount::clamped(20))),
        ))
        .with_zone(Zone::new("Logo".to_owned(), Topology::Single))
}

/// Checks that a faulted device is not ready, takes no lighting command, and that only a
/// listed device can be faulted.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_faulted_device_keeps_its_lighting_and_takes_no_command() {
    let mut list = DeviceList::new(vec![device(1, 10), device(2, 10)]).unwrap();
    let kept = list.get(DeviceId::new(1)).unwrap().lighting().unwrap();
    list.fault(DeviceId::new(1), Fault::Lost, "unplugged".to_owned())
        .unwrap();
    let faulted = list.get(DeviceId::new(1)).unwrap();
    assert_eq!(
        faulted.control,
        Control::Faulted {
            fault: Fault::Lost,
            lighting: kept
        }
    );
    assert_eq!(faulted.status(), Status::Faulted(Fault::Lost));
    assert_eq!(faulted.lighting(), Some(kept));
    assert_eq!(faulted.cause(), Some("unplugged"));
    let refused = list.apply(&Command::SetBrightness {
        target: Target::Device(DeviceId::new(1)),
        brightness: Brightness::FULL,
    });
    assert_eq!(
        refused,
        Err(CommandError::Faulted {
            device: DeviceId::new(1),
            fault: Fault::Lost
        })
    );
    assert_eq!(
        list.fault(DeviceId::new(9), Fault::NotOpened, String::new()),
        Err(ProtoError::UnknownDevice(DeviceId::new(9)))
    );
    assert_eq!(list.get(DeviceId::new(2)).unwrap().status(), Status::Ready);
    assert_eq!(list.revive(DeviceId::new(1)), Ok(true));
    assert_eq!(list.revive(DeviceId::new(1)), Ok(false));
    let revived = list.get(DeviceId::new(1)).unwrap();
    assert_eq!(
        (revived.control, revived.cause()),
        (Control::Driven(kept), None)
    );
}

/// Checks that a device added later gets a free place, and a second with its id or one
/// past the cap is refused and changes nothing.
///
/// # Panics
///
/// When the check fails.
#[test]
fn devices_are_added_once() {
    let mut list = DeviceList::new(vec![device(1, 10)]).unwrap();
    list.add(device(7, 10)).unwrap();
    assert!(list.get(DeviceId::new(7)).unwrap().place().is_some());
    assert_eq!(
        list.add(device(7, 4)),
        Err(ProtoError::DuplicateDevice(DeviceId::new(7)))
    );
    for id in 10..72 {
        list.add(bare(id)).unwrap();
    }
    assert_eq!(list.devices().len(), MAX_DEVICES);
    assert_eq!(
        list.add(bare(99)),
        Err(ProtoError::TooManyDevices { count: 65 })
    );
    assert_eq!(list.devices().len(), MAX_DEVICES);
}

/// Checks that a fan zone holds one colour per LED over every fan and both rings.
///
/// # Panics
///
/// When the check fails.
#[test]
fn fan_zone_sizes_its_leds_from_the_topology() {
    let zone = Zone::new(
        "Port 1".to_owned(),
        Topology::Fans {
            fans: FanCount::new(3).unwrap(),
            inner: LedCount::clamped(8),
            outer: LedCount::clamped(12),
        },
    );
    assert_eq!(zone.leds().len(), 60);
    assert_eq!(Topology::Single.led_count(), Some(1));
}

/// Checks that a device counts the LEDs of every zone, and has no count while a strip's
/// length is not set.
///
/// # Panics
///
/// When the check fails.
#[test]
fn device_counts_leds_over_its_zones() {
    let device = device(1, 10).with_zone(Zone::new("GPU".to_owned(), Topology::Single));
    assert_eq!(device.led_count(), Some(11));
    assert_eq!(unset_board().led_count(), None);
}

/// Checks that only a ready device gives its lighting as ready: not before its strips are
/// set, and never when it cannot be driven.
///
/// # Panics
///
/// When the check fails.
#[test]
fn only_a_ready_device_gives_ready_lighting() {
    let mut board = unset_board();
    assert_eq!(board.ready_lighting(), None);
    board
        .set_strip_counts(&[LedCount::clamped(3), LedCount::clamped(0)])
        .unwrap();
    assert_eq!(
        board.ready_lighting(),
        Some(Lighting::of(aurion_core::EffectKind::Solid))
    );
    board.control = Control::Unsupported;
    assert_eq!(board.ready_lighting(), None);
}

/// Checks that a driven device needs setup until its strips are set, and that an
/// unsupported one says so whatever its zones.
///
/// # Panics
///
/// When the check fails.
#[test]
fn status_follows_control_and_strip_lengths() {
    let mut board = unset_board();
    assert_eq!(board.status(), Status::NeedsSetup);
    assert_eq!(board.ready(), Err(NotReady::NeedsSetup));
    board
        .set_strip_counts(&[LedCount::clamped(3), LedCount::clamped(0)])
        .unwrap();
    assert_eq!(board.status(), Status::Ready);
    board.control = Control::Unsupported;
    assert_eq!(board.status(), Status::Unsupported);
    assert_eq!(board.ready(), Err(NotReady::Unsupported));
    assert_eq!(board.lighting(), None);
}

/// Checks that setting strip counts sizes each strip, in zone order, and leaves the
/// single zone alone.
///
/// # Panics
///
/// When the check fails.
#[test]
fn strip_counts_size_each_strip_in_order() {
    let mut board = unset_board();
    board
        .set_strip_counts(&[LedCount::clamped(3), LedCount::clamped(17)])
        .unwrap();
    let sizes: Vec<usize> = board.zones().iter().map(|zone| zone.leds().len()).collect();
    assert_eq!(sizes, vec![3, 17, 1]);
    assert_eq!(board.led_count(), Some(21));
}

/// Checks that one count over its header's maximum leaves every strip unchanged.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_bad_strip_count_changes_nothing() {
    let mut board = unset_board();
    let before = board.clone();
    assert_eq!(
        board.set_strip_counts(&[LedCount::clamped(3), LedCount::clamped(21)]),
        Err(ProtoError::TooManyLeds {
            device: DeviceId::new(4),
            zone: 1,
            count: LedCount::clamped(21),
            max: LedCount::clamped(20)
        })
    );
    assert_eq!(board, before);
}

/// Checks that the wrong number of strip counts is refused and named.
///
/// # Panics
///
/// When the check fails.
#[test]
fn strip_counts_must_match_the_strips() {
    let mut board = unset_board();
    assert_eq!(
        board.set_strip_counts(&[LedCount::clamped(3)]),
        Err(ProtoError::StripCountMismatch {
            expected: 2,
            got: 1
        })
    );
    assert_eq!(board.status(), Status::NeedsSetup);
}

/// Checks that a zone keeps the label printed beside its connector.
///
/// # Panics
///
/// When the check fails.
#[test]
fn zone_keeps_its_printed_label() {
    let zone = Zone::new("Header 1".to_owned(), Topology::Single).with_label("D_LED1".to_owned());
    assert_eq!(zone.label(), Some("D_LED1"));
    assert_eq!(Zone::new("P".to_owned(), Topology::Single).label(), None);
}

/// Checks that a list refuses two devices with one id and names that id.
///
/// # Panics
///
/// When the check fails.
#[test]
fn list_refuses_a_duplicate_id() {
    let error = DeviceList::new(vec![device(1, 4), device(2, 4), device(1, 5)]);
    assert_eq!(error, Err(ProtoError::DuplicateDevice(DeviceId::new(1))));
}

/// Checks the caps: one device past the most a list holds, and one zone past the most a
/// device may have, are each refused and named; the most of each is taken.
///
/// # Panics
///
/// When the check fails.
#[test]
fn lists_refuse_too_many_devices_or_zones() {
    let many = |count: u32| (1..=count).map(bare).collect::<Vec<_>>();
    assert!(DeviceList::new(many(64)).is_ok());
    assert_eq!(
        DeviceList::new(many(65)),
        Err(ProtoError::TooManyDevices { count: 65 })
    );
    let zones = |count: usize| {
        (0..count).fold(bare(7), |device, _| {
            device.with_zone(Zone::new("Z".to_owned(), Topology::Single))
        })
    };
    assert!(DeviceList::new(vec![zones(32)]).is_ok());
    assert_eq!(
        DeviceList::new(vec![bare(1), zones(33)]),
        Err(ProtoError::TooManyZones {
            device: DeviceId::new(7),
            count: 33
        })
    );
}

/// Checks that a list finds a device by id and not a missing one.
///
/// # Panics
///
/// When the check fails.
#[test]
fn list_finds_devices_by_id() {
    let list = DeviceList::new(vec![device(7, 4), device(9, 5)]).unwrap();
    assert_eq!(
        list.get(DeviceId::new(9)).and_then(Device::led_count),
        Some(5)
    );
    assert!(list.get(DeviceId::new(8)).is_none());
}

/// Returns a device with id `id` and one strip of 10 LEDs: a 160 by 14 box.
///
/// # Panics
///
/// Never: 10 LEDs fit a 1024 header.
fn strip_device(id: u32) -> Device {
    device(id, 10)
}

/// Checks that a list given no places spreads its devices over the space: four strips
/// take the four cells of a two by two grid, each centred in its cell.
///
/// # Panics
///
/// When the check fails.
#[test]
fn devices_without_places_are_spread() {
    let list = DeviceList::new((1..=4).map(strip_device).collect()).unwrap();
    let places: Vec<Option<RoomPoint>> = list.devices().iter().map(Device::place).collect();
    assert_eq!(
        places,
        vec![
            Some(RoomPoint::new(60, 93)),
            Some(RoomPoint::new(340, 93)),
            Some(RoomPoint::new(60, 293)),
            Some(RoomPoint::new(340, 293)),
        ]
    );
    assert_eq!(list.crowded(), &[]);
}

/// Checks a full space: a device the space has no free place for is placed apart from the
/// corner and named as crowded, and moving it takes the name off.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_device_with_no_room_is_named() {
    let tall = |id: u32, at: RoomPoint| {
        bare(id)
            .with_zone(Zone::new(
                "Fans".to_owned(),
                Topology::Fans {
                    fans: FanCount::new(9).unwrap(),
                    inner: LedCount::clamped(8),
                    outer: LedCount::clamped(12),
                },
            ))
            .with_place(at)
    };
    let full = vec![
        tall(1, RoomPoint::new(0, 0)),
        tall(2, RoomPoint::new(150, 0)),
        tall(3, RoomPoint::new(300, 0)),
        tall(4, RoomPoint::new(450, 0)),
        strip_device(5),
        strip_device(6),
    ];
    let mut list = DeviceList::new(full).unwrap();
    assert_eq!(list.crowded(), &[DeviceId::new(5), DeviceId::new(6)]);
    assert_eq!(
        list.get(DeviceId::new(6)).and_then(Device::place),
        Some(RoomPoint::new(20, 20))
    );
    list.set_place(DeviceId::new(5), RoomPoint::new(9, 9))
        .unwrap();
    assert_eq!(list.crowded(), &[DeviceId::new(6)]);
}

/// Checks a box taller than the least space: a zone of sixteen fans grows the space.
///
/// The space grows to 632 units, the box stays inside however far it is moved, and a
/// longer strip on another device grows nothing it does not need to.
///
/// # Panics
///
/// When the check fails.
#[test]
fn the_space_grows_to_hold_a_tall_zone() {
    let tall = bare(1).with_zone(Zone::new(
        "Fans".to_owned(),
        Topology::Fans {
            fans: FanCount::new(16).unwrap(),
            inner: LedCount::clamped(8),
            outer: LedCount::clamped(12),
        },
    ));
    let mut list = DeviceList::new(vec![tall, unset_board()]).unwrap();
    assert_eq!(list.space(), RoomSize::new(560, 632).unwrap());
    list.set_place(DeviceId::new(1), RoomPoint::new(9000, 9000))
        .unwrap();
    assert_eq!(
        list.get(DeviceId::new(1)).and_then(Device::place),
        Some(RoomPoint::new(528, 0))
    );
    list.set_strip_counts(
        DeviceId::new(4),
        &[LedCount::clamped(10), LedCount::clamped(20)],
    )
    .unwrap();
    assert_eq!(list.space(), RoomSize::new(560, 632).unwrap());
}

/// Checks that a device arriving later gets a free place, not the corner another holds.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_late_device_lands_clear_of_the_others() {
    let placed = strip_device(1).with_place(RoomPoint::new(0, 0));
    let list = DeviceList::new(vec![placed, strip_device(2)]).unwrap();
    assert_eq!(
        list.get(DeviceId::new(2)).and_then(Device::place),
        Some(RoomPoint::new(0, 80))
    );
}

/// Checks that a move past the right and bottom edges stops with the box inside the space,
/// one past the top-left stops at the corner, and an unknown device is refused.
///
/// # Panics
///
/// When the check fails.
#[test]
fn places_stay_inside_the_space() {
    let mut list = DeviceList::new(vec![strip_device(1)]).unwrap();
    let id = DeviceId::new(1);
    list.set_place(id, RoomPoint::new(5000, 5000)).unwrap();
    assert_eq!(
        list.get(id).and_then(Device::place),
        Some(RoomPoint::new(400, 386))
    );
    list.set_place(id, RoomPoint::new(-7, -9)).unwrap();
    assert_eq!(
        list.get(id).and_then(Device::place),
        Some(RoomPoint::new(0, 0))
    );
    let far = strip_device(2).with_place(RoomPoint::new(999, 999));
    let kept = DeviceList::new(vec![far]).unwrap();
    assert_eq!(
        kept.get(DeviceId::new(2)).and_then(Device::place),
        Some(RoomPoint::new(400, 386))
    );
    assert_eq!(
        list.set_place(DeviceId::new(9), RoomPoint::new(1, 1)),
        Err(ProtoError::UnknownDevice(DeviceId::new(9)))
    );
}

/// Checks that a renewed device keeps its place and lighting and takes its new zones, and that
/// an unknown id is refused.
///
/// # Panics
///
/// When the check fails.
#[test]
fn a_renewed_device_keeps_its_place_and_lighting() {
    let mut list = DeviceList::new(vec![device(1, 10), device(2, 10)]).unwrap();
    let place = list.get(DeviceId::new(1)).unwrap().place();
    let lighting = list.get(DeviceId::new(1)).unwrap().lighting();
    list.fault(DeviceId::new(1), Fault::NotOpened, String::new())
        .unwrap();
    let fresh = bare(1).with_zone(Zone::new("Card".to_owned(), Topology::Single));
    list.renew(fresh).unwrap();
    let renewed = list.get(DeviceId::new(1)).unwrap();
    assert_eq!(renewed.place(), place);
    assert_eq!(renewed.lighting(), lighting);
    assert_eq!(renewed.status(), Status::Ready);
    assert_eq!(renewed.zones().len(), 1);
    assert_eq!(
        list.renew(bare(9)),
        Err(ProtoError::UnknownDevice(DeviceId::new(9)))
    );
}
