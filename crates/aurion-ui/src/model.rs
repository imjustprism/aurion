//! What the table and inspector say about the devices: plain names, summary lines, the values
//! the driven devices share, and which row the keyboard moves to. Pure functions of the model.

use aurion_core::{EffectKind, EffectParams, ParamId, Rgb8, RunAcross};
use aurion_proto::{
    Brightness, CommandError, Device, DeviceId, DeviceKind, DeviceList, Hardware, Lighting,
    ProtoError, Status, Topology,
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
    /// The one device selected needs its LED counts first.
    NeedsSetup,
    /// The one device selected cannot be driven.
    Unsupported,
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
                .map_or(Readiness::NothingReady, |device| match device.status() {
                    Status::Ready => Readiness::Ready,
                    Status::NeedsSetup => Readiness::NeedsSetup,
                    Status::Unsupported => Readiness::Unsupported,
                })
        }
    }
}

/// Returns what the ready devices of `list` share.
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
        params: Shared::of(driven(list).map(|lighting| lighting.params)),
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

/// Returns the LEDs of `list` whose count Aurion knows.
pub(crate) fn known_leds(list: &DeviceList) -> usize {
    list.devices()
        .iter()
        .filter_map(Device::led_count)
        .fold(0, usize::saturating_add)
}

/// Returns whether `device` has a strip, whose LED count the user enters.
pub(crate) fn has_strips(device: &Device) -> bool {
    device.zones().iter().any(|zone| match zone.topology() {
        Topology::Strip(_) => true,
        Topology::Fans { .. } | Topology::Single => false,
    })
}

/// What the selected lights give the accent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Accent {
    /// They show one colour.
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
        CommandError::Param(_) => "That value does not fit this setting".to_owned(),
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

/// How much one new frame moves the smoothed frame rate: a tenth.
const FPS_WEIGHT: f32 = 0.1;

/// Returns the frame rate smoothed over recent frames, given the smoothed rate so far and the
/// gap since the last frame; `None` until a gap is known.
pub(crate) fn smoothed_fps(previous: Option<f32>, gap: Option<std::time::Duration>) -> Option<f32> {
    let seconds = gap?.as_secs_f32();
    if seconds <= 0. {
        return previous;
    }
    let now = 1. / seconds;
    Some(previous.map_or(now, |before| (now - before).mul_add(FPS_WEIGHT, before)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurion_proto::LedCount;

    /// Returns the sample list with the motherboard's three headers set to 20, 0 and 40.
    ///
    /// # Panics
    ///
    /// When the samples change so that the motherboard is missing or refuses the counts.
    fn counted_samples() -> DeviceList {
        let mut list = crate::sample::devices().unwrap();
        list.get_mut(DeviceId::new(2))
            .unwrap()
            .set_strip_counts(&[
                LedCount::clamped(20),
                LedCount::clamped(0),
                LedCount::clamped(40),
            ])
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
        if let Some(lighting) = both.get_mut(DeviceId::new(1)).unwrap().lighting_mut() {
            lighting.brightness = Brightness::new(41).unwrap();
        }
        let both = together(&both);
        assert_eq!(both.effect, Shared::Mixed);
        assert_eq!(both.colour, Shared::Same(Rgb8::new(255, 122, 0)));
        assert_eq!(both.brightness, Shared::Mixed);
        assert_eq!(both.mean, Brightness::new(70));
        assert_eq!(together(&DeviceList::default()).mean, None);
        assert_eq!(together(&DeviceList::default()).effect, Shared::None);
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
            Readiness::NeedsSetup
        );
        assert_eq!(
            readiness(&list, Pick::Device(DeviceId::new(3))),
            Readiness::Unsupported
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
        if let Some(lighting) = list.get_mut(DeviceId::new(1)).unwrap().lighting_mut() {
            lighting.effect = EffectKind::Solid;
        }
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

    /// Checks the frame rate: the first gap gives its own rate, later gaps move it a tenth of
    /// the way, and no gap gives nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn frame_rate_is_smoothed() {
        use std::time::Duration;
        let close = |got: Option<f32>, want: f32| got.is_some_and(|got| (got - want).abs() < 0.01);
        assert!(close(
            smoothed_fps(None, Some(Duration::from_millis(20))),
            50.
        ));
        assert!(close(
            smoothed_fps(Some(50.), Some(Duration::from_millis(10))),
            55.
        ));
        assert_eq!(smoothed_fps(None, None), None);
    }
}
