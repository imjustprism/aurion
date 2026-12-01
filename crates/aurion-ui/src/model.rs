//! What the table and inspector say about the devices: plain names, summary lines, the values
//! the driven devices share, and which row the keyboard moves to. Pure functions of the model.

use aurion_core::{EffectKind, EffectParams, ParamId, Rgb8, RunAcross, VariantArray as _};
use aurion_proto::{
    Brightness, CommandError, Control, Device, DeviceId, DeviceKind, DeviceList, Hardware,
    Lighting, NotReady, ProtoError, Reach, Status, Unit,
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
        DeviceKind::FanHub => ("fan hub", "hub", IconName::Fan),
        DeviceKind::Motherboard => ("motherboard", "board", IconName::CircuitBoard),
        DeviceKind::Graphics => ("graphics card", "card", IconName::Gpu),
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

/// Returns what `device` itself shows of an effect, such as `shows one colour per port`.
///
/// What the service says a user should know of it follows; `None` when it shows every LED as
/// the preview does and nothing more is said.
pub(crate) fn reach(device: &Device) -> Option<String> {
    let shows = match device.reach {
        Reach::EveryLed => None,
        Reach::OneColourPer(Unit::Port) => Some("shows one colour per port"),
        Reach::OneColourPer(Unit::Header) => Some("shows one colour per header"),
        Reach::OneColourPer(Unit::Card) => Some("shows one colour for the whole card"),
    };
    match (shows, device.caveat.as_deref()) {
        (None, None) => None,
        (Some(shows), None) => Some(shows.to_owned()),
        (None, Some(caveat)) => Some(caveat.to_owned()),
        (Some(shows), Some(caveat)) => Some(format!("{shows}; {caveat}")),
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

/// Returns `count` and the noun for it, such as `1 fan` or `12 fans`.
pub(crate) fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Returns the LEDs of `list` that can light: those of the devices ready to light. A device
/// Aurion cannot drive, or one whose counts are not set, adds none.
pub(crate) fn lit_leds(list: &DeviceList) -> usize {
    list.devices()
        .iter()
        .filter_map(lit_count)
        .fold(0, usize::saturating_add)
}

/// Returns the LEDs of `device` that can light: its count while it is ready to light, else
/// none.
pub(crate) fn lit_count(device: &Device) -> Option<usize> {
    device.ready_lighting().and_then(|_| device.led_count())
}

/// Returns how many devices of `list` wait for their LED counts.
pub(crate) fn needing_counts(list: &DeviceList) -> usize {
    list.devices()
        .iter()
        .filter(|device| match device.status() {
            Status::NeedsSetup => true,
            Status::Ready | Status::Unsupported | Status::Faulted(_) => false,
        })
        .count()
}

/// Returns whether `device` has a strip, whose LED count the user enters.
pub(crate) fn has_strips(device: &Device) -> bool {
    device
        .zones()
        .iter()
        .any(|zone| zone.topology().strip().is_some())
}

/// What the selected lights give the accent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Accent {
    /// They share one effect that takes a main colour, and that main colour, such as a
    /// gradient's first colour.
    Lit(Rgb8),
    /// They make their own colours, or differ.
    Many,
    /// Nothing is lit.
    Unlit,
}

/// Returns the accent `effect` and `colour` give.
fn accent_of(effect: Shared<EffectKind>, colour: Shared<Rgb8>) -> Accent {
    match (effect, colour) {
        (Shared::Same(effect), Shared::Same(colour)) if effect.uses(ParamId::Colour) => {
            Accent::Lit(colour)
        }
        (Shared::None, _) => Accent::Unlit,
        (Shared::Same(_) | Shared::Mixed, _) => Accent::Many,
    }
}

/// Returns the accent of `pick` in `list`: the one colour its lights show, many colours, or
/// nothing lit.
pub(crate) fn accent(list: &DeviceList, pick: Pick) -> Accent {
    match pick {
        Pick::All => {
            let all = together(list);
            accent_of(all.effect, all.colour)
        }
        Pick::Device(id) => {
            list.get(id)
                .and_then(Device::lighting)
                .map_or(Accent::Unlit, |lighting| {
                    accent_of(
                        Shared::Same(lighting.effect),
                        Shared::Same(lighting.params.colour),
                    )
                })
        }
    }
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

    /// Checks the accent: the hub's rainbow gives many colours, a solid colour gives that
    /// colour, and an unsupported device gives nothing lit.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn accent_follows_the_lights() {
        let mut list = crate::sample::devices().unwrap();
        assert_eq!(accent(&list, Pick::Device(DeviceId::new(1))), Accent::Many);
        relight(&mut list, 1, |lighting| lighting.effect = EffectKind::Solid);
        assert_eq!(
            accent(&list, Pick::Device(DeviceId::new(1))),
            Accent::Lit(Rgb8::new(255, 122, 0))
        );
        assert_eq!(
            accent(&list, Pick::All),
            Accent::Lit(Rgb8::new(255, 122, 0))
        );
        assert_eq!(accent(&list, Pick::Device(DeviceId::new(3))), Accent::Unlit);
    }

    /// Checks the LEDs that can light on the samples: the hub's 240; the card Aurion cannot
    /// drive adds its one LED to none of them, and the board waiting for counts is counted
    /// as waiting.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_lights_that_can_light_are_counted() {
        let list = crate::sample::devices().unwrap();
        assert_eq!(lit_leds(&list), 240);
        assert_eq!(needing_counts(&list), 1);
        assert_eq!(lit_leds(&DeviceList::default()), 0);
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
        assert_eq!(get(2).status(), Status::Faulted(aurion_proto::Fault::Lost));
        assert_eq!(
            not_driven(get(3)).as_deref(),
            Some("Aurion can't set the Sapphire graphics card's lights yet")
        );
        assert_eq!(reach(get(1)), None);
        let port = get(1).clone().with_reach(Reach::OneColourPer(Unit::Port));
        assert_eq!(reach(&port).as_deref(), Some("shows one colour per port"));
        let card = get(3).clone().with_reach(Reach::OneColourPer(Unit::Card));
        assert_eq!(
            reach(&card).as_deref(),
            Some("shows one colour for the whole card")
        );
        let warned = card.with_caveat("reds show dim".to_owned());
        assert_eq!(
            reach(&warned).as_deref(),
            Some("shows one colour for the whole card; reds show dim")
        );
    }
}
