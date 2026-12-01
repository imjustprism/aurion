//! What the table and inspector say about the devices: plain names, summary lines, the values
//! the driven devices share, and which row the keyboard moves to. Pure functions of the model.

use aurion_core::{EffectKind, EffectParams, ParamId, Rgb8, RunAcross, VariantArray as _};
use aurion_proto::{
    Brightness, CommandError, Control, Device, DeviceId, DeviceKind, DeviceList, Hardware,
    Lighting, NotReady, ProtoError, Reach, Unit,
};
use gpui_kit::assets::IconName;

/// The row the inspector shows: `All lights` or one device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Pick {
    /// Every device at once.
    All,
    /// One device.
    Device(DeviceId),
}

/// A value read from several devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shared<T> {
    /// No device had one.
    None,
    /// Every device had this one.
    Same(T),
    /// The devices differ.
    Mixed,
}

impl<T: PartialEq + Copy> Shared<T> {
    /// Returns the shared value turned by `turn`, keeping none and mixed as they are.
    pub(crate) fn map<U>(self, turn: impl FnOnce(T) -> U) -> Shared<U> {
        match self {
            Self::None => Shared::None,
            Self::Same(value) => Shared::Same(turn(value)),
            Self::Mixed => Shared::Mixed,
        }
    }

    /// Returns what `values` have in common.
    fn of(values: impl IntoIterator<Item = T>) -> Self {
        values
            .into_iter()
            .fold(Self::None, |shared, value| match shared {
                Self::None => Self::Same(value),
                Self::Same(seen) if seen == value => Self::Same(seen),
                Self::Same(_) | Self::Mixed => Self::Mixed,
            })
    }
}

/// The lighting of every device Aurion drives and that is set up, read together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Together {
    /// Their effect.
    pub(crate) effect: Shared<EffectKind>,
    /// Their parameters.
    pub(crate) params: Shared<EffectParams>,
    /// Their main colour.
    pub(crate) colour: Shared<Rgb8>,
    /// Their brightness.
    pub(crate) brightness: Shared<Brightness>,
    /// What their effect runs along.
    pub(crate) run: Shared<RunAcross>,
    /// Their average brightness, rounded down, where the slider sits when they differ.
    pub(crate) mean: Option<Brightness>,
}

/// Returns the lighting of each device in `list` that is ready to light.
pub(crate) fn driven(list: &DeviceList) -> impl Iterator<Item = Lighting> + '_ {
    list.devices().iter().filter_map(Device::ready_lighting)
}

/// What the selected lights can take from the Lighting dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Readiness {
    /// The controls change at least one device.
    Ready,
    /// The one device selected cannot light yet, for this reason.
    NotReady(NotReady),
    /// The controls would change nothing: no device is ready, or the device is gone.
    NothingReady,
}

/// Returns what `pick` in `list` can take from the Lighting dock.
pub(crate) fn readiness(list: &DeviceList, pick: Pick) -> Readiness {
    match pick {
        Pick::All if driven(list).next().is_some() => Readiness::Ready,
        Pick::All => Readiness::NothingReady,
        Pick::Device(id) => {
            list.get(id)
                .map_or(Readiness::NothingReady, |device| match device.ready() {
                    Ok(_) => Readiness::Ready,
                    Err(why) => Readiness::NotReady(why),
                })
        }
    }
}

/// Returns `lighting`'s parameters as its effect sees them: every one the effect does not take
/// at its base value, so two lightings that differ only there compare equal.
fn taken(lighting: Lighting) -> EffectParams {
    ParamId::VARIANTS
        .iter()
        .filter(|id| !lighting.effect.uses(**id))
        .fold(lighting.params, |params, id| {
            params.with(EffectParams::BASE.get(*id))
        })
}

/// Returns what the ready devices of `list` share; their parameters are compared only where
/// their effect takes them.
pub(crate) fn together(list: &DeviceList) -> Together {
    let (count, total) = driven(list).fold((0_u32, 0_u32), |(count, total), lighting| {
        (count + 1, total + u32::from(lighting.brightness.percent()))
    });
    let mean = (count > 0)
        .then(|| u8::try_from(total / count.max(1)).ok())
        .flatten()
        .and_then(Brightness::new);
    Together {
        effect: Shared::of(driven(list).map(|lighting| lighting.effect)),
        params: Shared::of(driven(list).map(taken)),
        colour: Shared::of(driven(list).map(|lighting| lighting.params.colour)),
        brightness: Shared::of(driven(list).map(|lighting| lighting.brightness)),
        run: Shared::of(driven(list).map(|lighting| lighting.run)),
        mean,
    }
}

/// Returns what the app shows for a kind of device, the one table a new kind is added to:
/// its name as the user sees it, its short word as in "this card", and its icon.
const fn kind_facts(kind: DeviceKind) -> (&'static str, &'static str, IconName) {
    match kind {
        DeviceKind::FanHub => ("fan hub", "hub", IconName::Wind),
        DeviceKind::Motherboard => ("motherboard", "board", IconName::Cpu),
        DeviceKind::Graphics => ("graphics card", "card", IconName::Monitor),
    }
}

/// Returns the name of a device kind as the user sees it.
const fn kind_name(kind: DeviceKind) -> &'static str {
    kind_facts(kind).0
}

/// Returns the short word for a kind of device, as in "this card".
pub(crate) const fn short_name(kind: DeviceKind) -> &'static str {
    kind_facts(kind).1
}

/// Returns the icon of a kind of device.
pub(crate) const fn kind_icon(kind: DeviceKind) -> IconName {
    kind_facts(kind).2
}

/// Returns why `device` takes no lighting, in plain words, or `None` while it is driven.
pub(crate) fn not_driven(device: &Device) -> Option<String> {
    let name = friendly_name(device);
    match device.control {
        Control::Driven(_) => None,
        Control::Unsupported => Some(format!("Aurion can't set the {name}'s lights yet")),
        Control::Faulted { fault, .. } => Some(match device.cause() {
            Some(cause) => format!("The {name} is not driven: {fault} ({cause})"),
            None => format!("The {name} is not driven: {fault}"),
        }),
    }
}

/// Returns the line under `device`'s title: how many units it has and what it shows of an
/// effect, such as `4 ports, one colour each`, then what the service says a user should know
/// of it.
pub(crate) fn units_line(device: &Device) -> String {
    let units = device.zones().len();
    let shows = match device.reach {
        Reach::EveryLed => {
            let leds = device.led_count().map_or_else(String::new, |count| {
                format!(", {}", counted(count, "LED", "LEDs"))
            });
            format!("{}{leds}", counted(units, "zone", "zones"))
        }
        Reach::OneColourPer(Unit::Port) => {
            format!("{}, one colour each", counted(units, "port", "ports"))
        }
        Reach::OneColourPer(Unit::Header) => {
            format!("{}, one colour each", counted(units, "header", "headers"))
        }
        Reach::OneColourPer(Unit::Card) => "One colour for the whole card".to_owned(),
    };
    match device.caveat.as_deref() {
        Some(caveat) => format!("{shows}; {caveat}"),
        None => shows,
    }
}

/// Returns the device's name in plain words, such as `Lian Li fan hub`.
pub(crate) fn friendly_name(device: &Device) -> String {
    format!("{} {}", device.vendor, kind_name(device.kind))
}

/// Returns a device's USB id as the user sees it, `VVVV:PPPP`.
pub(crate) fn usb_id(hardware: &Hardware) -> String {
    format!("{}:{}", hardware.vendor, hardware.product)
}

/// Returns `names` with each one that came before numbered from the second on, so two devices
/// of one vendor and kind read apart: `Lian Li fan hub`, `Lian Li fan hub 2`.
pub(crate) fn told_apart(names: Vec<String>) -> Vec<String> {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    names
        .into_iter()
        .map(|name| {
            let count = seen.entry(name.clone()).or_insert(0);
            *count = count.saturating_add(1);
            if *count == 1 {
                name
            } else {
                format!("{name} {count}")
            }
        })
        .collect()
}

/// Returns `count` and the noun for it, such as `1 fan` or `12 fans`.
pub(crate) fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Returns whether `device` has a strip, whose LED count the user enters.
pub(crate) fn has_strips(device: &Device) -> bool {
    device
        .zones()
        .iter()
        .any(|zone| zone.topology().strip().is_some())
}

/// Returns parameter `param`'s name in a sentence, lower case.
const fn param_word(param: ParamId) -> &'static str {
    match param {
        ParamId::Colour => "colour",
        ParamId::Colour2 => "second colour",
        ParamId::Speed => "speed",
        ParamId::Direction => "direction",
        ParamId::Size => "size",
        ParamId::Density => "density",
    }
}

/// Returns why the model refused a change, in plain words that name the device and header
/// from `list`, never an id; without a closing full stop.
pub(crate) fn refusal(list: &DeviceList, error: &CommandError) -> String {
    let device = |id: DeviceId| {
        list.get(id)
            .map_or_else(|| format!("Device {}", id.get()), friendly_name)
    };
    match *error {
        CommandError::UnknownDevice(_) => "That device is no longer connected".to_owned(),
        CommandError::NotDrivable(id) => {
            format!("Aurion can't set the {}'s lights yet", device(id))
        }
        CommandError::Faulted { device: id, fault } => {
            format!("The {} is not driven: {fault}", device(id))
        }
        CommandError::CountsNotSet(id) => format!("The {} needs its LED counts first", device(id)),
        CommandError::NothingReady => "No device is ready to light".to_owned(),
        CommandError::ParamNotTaken {
            device: id,
            effect,
            param,
        } => format!(
            "{} on the {} has no {} to set",
            effect.name(),
            device(id),
            param_word(param)
        ),
        CommandError::Model(model) => match model {
            ProtoError::TooManyLeds {
                device: id,
                zone,
                max,
                ..
            } => {
                let header = list
                    .get(id)
                    .and_then(|found| found.zones().get(zone))
                    .map_or_else(|| "A header".to_owned(), |part| part.name().to_owned());
                format!("{header} drives at most {} LEDs", max.value())
            }
            ProtoError::StripCountMismatch { expected, got } => {
                format!("The board has {expected} headers but {got} counts were sent")
            }
            ProtoError::UnknownDevice(_) => "That device is no longer connected".to_owned(),
            ProtoError::DuplicateDevice(id) => format!("Two devices share id {}", id.get()),
            ProtoError::TooManyDevices { count } => {
                format!("{count} devices is more than Aurion shows at once")
            }
            ProtoError::TooManyZones { device: id, count } => {
                format!(
                    "The {} has {count} zones, more than Aurion shows",
                    device(id)
                )
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks names told apart: the first as it is, each later one numbered, others untouched.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn same_names_are_numbered() {
        let names = [
            "Lian Li fan hub",
            "Sapphire graphics card",
            "Lian Li fan hub",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(
            told_apart(names),
            [
                "Lian Li fan hub",
                "Sapphire graphics card",
                "Lian Li fan hub 2"
            ]
        );
    }
    use aurion_proto::LedCount;

    /// Changes the lighting of device `id` in `list` with `edit`, through a command as a view
    /// would.
    ///
    /// # Panics
    ///
    /// When the device is missing or not ready to light.
    fn relight(list: &mut DeviceList, id: u32, edit: impl FnOnce(&mut Lighting)) {
        let id = DeviceId::new(id);
        let mut lighting = list.get(id).and_then(Device::ready_lighting).unwrap();
        edit(&mut lighting);
        list.apply(&aurion_proto::Command::SetLighting {
            target: aurion_proto::Target::Device(id),
            lighting,
        })
        .unwrap();
    }

    /// Returns the sample list with the motherboard's three headers set to 20, 0 and 40.
    ///
    /// # Panics
    ///
    /// When the samples change so that the motherboard is missing or refuses the counts.
    fn counted_samples() -> DeviceList {
        let mut list = crate::sample::devices().unwrap();
        list.apply(&aurion_proto::Command::SetStripCounts {
            device: DeviceId::new(2),
            counts: vec![
                LedCount::clamped(20),
                LedCount::clamped(0),
                LedCount::clamped(40),
            ],
        })
        .unwrap();
        list
    }

    /// Checks plain names, and that a port says its fans while a header says nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn names_use_plain_words() {
        let list = crate::sample::devices().unwrap();
        let hub = list.get(DeviceId::new(1)).unwrap();
        assert_eq!(friendly_name(hub), "Lian Li fan hub");
        assert_eq!(
            friendly_name(list.get(DeviceId::new(3)).unwrap()),
            "Sapphire graphics card"
        );
        assert_eq!(counted(1, "LED", "LEDs"), "1 LED");
    }

    /// Checks that only devices ready to light are read together: before setup only the hub
    /// counts, after it the hub and the board differ in effect but share colour.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn together_reads_only_ready_devices() {
        let list = crate::sample::devices().unwrap();
        let hub_only = together(&list);
        assert_eq!(hub_only.effect, Shared::Same(EffectKind::Rainbow));
        assert_eq!(hub_only.mean, Brightness::new(100));
        let mut both = counted_samples();
        relight(&mut both, 1, |lighting| {
            lighting.brightness = Brightness::new(41).unwrap();
        });
        let both = together(&both);
        assert_eq!(both.effect, Shared::Mixed);
        assert_eq!(both.colour, Shared::Same(Rgb8::new(255, 122, 0)));
        assert_eq!(both.brightness, Shared::Mixed);
        assert_eq!(both.mean, Brightness::new(70));
        assert_eq!(together(&DeviceList::default()).mean, None);
        assert_eq!(together(&DeviceList::default()).effect, Shared::None);
    }

    /// Checks that ready devices share their parameters when they differ only in one their
    /// effect does not take: two waves with different second colours share, a different speed
    /// does not.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn shared_parameters_ignore_what_the_effect_does_not_take() {
        use aurion_core::{Param, Speed};
        let mut list = counted_samples();
        let wave = |colour2: Rgb8| Lighting {
            params: EffectParams::for_effect(EffectKind::Wave).with(Param::Colour2(colour2)),
            ..Lighting::of(EffectKind::Wave)
        };
        for (id, second) in [(1, Rgb8::new(1, 2, 3)), (2, Rgb8::new(30, 20, 10))] {
            relight(&mut list, id, |lighting| *lighting = wave(second));
        }
        let shared = together(&list).params;
        assert_eq!(
            shared,
            Shared::Same(
                EffectParams::for_effect(EffectKind::Wave)
                    .with(Param::Colour2(EffectParams::BASE.colour2))
            )
        );
        relight(&mut list, 2, |lighting| {
            lighting.params = lighting.params.with(Param::Speed(Speed::new(9).unwrap()));
        });
        assert_eq!(together(&list).params, Shared::Mixed);
    }

    /// Checks what the dock can change: All lights while a device is ready, nothing on an empty
    /// list, and each device by its status, with a missing one changing nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn readiness_names_what_the_dock_can_change() {
        let list = crate::sample::devices().unwrap();
        assert_eq!(readiness(&list, Pick::All), Readiness::Ready);
        assert_eq!(
            readiness(&DeviceList::default(), Pick::All),
            Readiness::NothingReady
        );
        assert_eq!(
            readiness(&list, Pick::Device(DeviceId::new(1))),
            Readiness::Ready
        );
        assert_eq!(
            readiness(&list, Pick::Device(DeviceId::new(2))),
            Readiness::NotReady(NotReady::NeedsSetup)
        );
        assert_eq!(
            readiness(&list, Pick::Device(DeviceId::new(3))),
            Readiness::NotReady(NotReady::Unsupported)
        );
        assert_eq!(
            readiness(&list, Pick::Device(DeviceId::new(9))),
            Readiness::NothingReady
        );
    }

    /// Checks refusals: each names the device or header by its name, never by its id.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn refusals_name_devices_and_headers() {
        let list = crate::sample::devices().unwrap();
        let said = |error: CommandError| refusal(&list, &error);
        assert_eq!(
            said(CommandError::NotDrivable(DeviceId::new(3))),
            "Aurion can't set the Sapphire graphics card's lights yet"
        );
        assert_eq!(
            said(CommandError::CountsNotSet(DeviceId::new(2))),
            "The Gigabyte motherboard needs its LED counts first"
        );
        assert_eq!(
            said(CommandError::ParamNotTaken {
                device: DeviceId::new(1),
                effect: EffectKind::Rainbow,
                param: ParamId::Colour,
            }),
            "Rainbow on the Lian Li fan hub has no colour to set"
        );
        let too_many = ProtoError::TooManyLeds {
            device: DeviceId::new(2),
            zone: 1,
            count: LedCount::clamped(2000),
            max: LedCount::clamped(1024),
        };
        assert_eq!(
            said(CommandError::Model(too_many)),
            "Header 2 drives at most 1024 LEDs"
        );
        assert_eq!(
            said(CommandError::UnknownDevice(DeviceId::new(9))),
            "That device is no longer connected"
        );
        let mismatch = ProtoError::StripCountMismatch {
            expected: 3,
            got: 2,
        };
        assert_eq!(
            said(CommandError::Model(mismatch)),
            "The board has 3 headers but 2 counts were sent"
        );
        assert!(!said(CommandError::NothingReady).contains("DeviceId"));
    }

    /// Checks what the app says of a device it does not drive and of one that shows one
    /// colour per unit, on a hub, a faulted board and the unsupported sample card.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn faults_and_reach_are_said_plainly() {
        let mut list = crate::sample::devices().unwrap();
        list.fault(
            DeviceId::new(2),
            aurion_proto::Fault::Lost,
            "the device was removed".to_owned(),
        )
        .unwrap();
        let get = |id: u32| list.get(DeviceId::new(id)).unwrap();
        assert_eq!(not_driven(get(1)), None);
        assert_eq!(
            not_driven(get(2)).as_deref(),
            Some(concat!(
                "The Gigabyte motherboard is not driven: it stopped answering while Aurion ",
                "drove it (the device was removed)"
            ))
        );
        assert_eq!(
            get(2).status(),
            aurion_proto::Status::Faulted(aurion_proto::Fault::Lost)
        );
        assert_eq!(
            not_driven(get(3)).as_deref(),
            Some("Aurion can't set the Sapphire graphics card's lights yet")
        );
        let every = get(1).clone().with_reach(Reach::EveryLed);
        assert_eq!(units_line(&every), "4 zones, 240 LEDs");
        let uncounted = get(2).clone().with_reach(Reach::EveryLed);
        assert_eq!(units_line(&uncounted), "3 zones");
        assert_eq!(units_line(get(1)), "4 ports, one colour each");
        let port = get(1).clone().with_reach(Reach::OneColourPer(Unit::Port));
        assert_eq!(units_line(&port), "4 ports, one colour each");
        let header = get(2).clone().with_reach(Reach::OneColourPer(Unit::Header));
        assert_eq!(units_line(&header), "3 headers, one colour each");
        let card = get(3).clone().with_reach(Reach::OneColourPer(Unit::Card));
        assert_eq!(units_line(&card), "One colour for the whole card");
        let warned = card.with_caveat("reds show dim".to_owned());
        assert_eq!(
            units_line(&warned),
            "One colour for the whole card; reds show dim"
        );
    }
}
