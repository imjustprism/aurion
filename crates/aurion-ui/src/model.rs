//! What the table and inspector say about the devices: plain names, summary lines, the values
//! the driven devices share, and which row the keyboard moves to. Pure functions of the model.

use aurion_core::Rgb8;
use aurion_proto::{
    Brightness, Device, DeviceId, DeviceKind, DeviceList, Effect, Lighting, Status, Topology, Zone,
};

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
    pub(crate) effect: Shared<Effect>,
    /// Their colour.
    pub(crate) colour: Shared<Rgb8>,
    /// Their brightness.
    pub(crate) brightness: Shared<Brightness>,
    /// Their average brightness, rounded down, where the slider sits when they differ.
    pub(crate) mean: Option<Brightness>,
}

/// Returns the lighting of each device in `list` that is ready to light.
pub(crate) fn driven(list: &DeviceList) -> impl Iterator<Item = Lighting> + '_ {
    list.devices()
        .iter()
        .filter(|device| device.status() == Status::Ready)
        .filter_map(Device::lighting)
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
        colour: Shared::of(driven(list).map(|lighting| lighting.colour)),
        brightness: Shared::of(driven(list).map(|lighting| lighting.brightness)),
        mean,
    }
}

/// Returns the name of a device kind as the user sees it.
const fn kind_name(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::FanHub => "fan hub",
        DeviceKind::Motherboard => "motherboard",
        DeviceKind::Graphics => "graphics card",
    }
}

/// Returns the short word for a kind of device, as in "this card".
pub(crate) const fn short_name(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::FanHub => "hub",
        DeviceKind::Motherboard => "board",
        DeviceKind::Graphics => "card",
    }
}

/// Returns what each effect looks like, in one sentence.
pub(crate) const fn effect_hint(effect: Effect) -> &'static str {
    match effect {
        Effect::Static => "One colour that does not move.",
        Effect::Breathing => "One colour that fades in and out.",
        Effect::Rainbow => "Runs through every colour.",
        Effect::Wave => "A band of colour that travels across the lights.",
    }
}

/// Returns the device's name in plain words, such as `Lian Li fan hub`.
pub(crate) fn friendly_name(device: &Device) -> String {
    format!("{} {}", device.vendor, kind_name(device.kind))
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

/// Returns the fans of `zone`; zero for a strip or a single light.
pub(crate) fn fans(zone: &Zone) -> usize {
    match zone.topology() {
        Topology::Fans { fans, .. } => usize::from(fans.0),
        Topology::Strip(_) | Topology::Single => 0,
    }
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
fn accent_of(effect: Shared<Effect>, colour: Shared<Rgb8>) -> Accent {
    match (effect, colour) {
        (Shared::Same(effect), Shared::Same(colour)) if effect.uses_colour() => Accent::Lit(colour),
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
        Pick::Device(id) => list
            .get(id)
            .and_then(Device::lighting)
            .map_or(Accent::Unlit, |lighting| {
                accent_of(Shared::Same(lighting.effect), Shared::Same(lighting.colour))
            }),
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
        list.get_mut(DeviceId(2))
            .unwrap()
            .set_strip_counts(&[LedCount(20), LedCount(0), LedCount(40)])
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
        let hub = list.get(DeviceId(1)).unwrap();
        assert_eq!(friendly_name(hub), "Lian Li fan hub");
        assert_eq!(
            friendly_name(list.get(DeviceId(3)).unwrap()),
            "Sapphire graphics card"
        );
        assert_eq!(fans(&hub.zones()[0]), 3);
        assert_eq!(fans(&list.get(DeviceId(2)).unwrap().zones()[0]), 0);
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
        assert_eq!(hub_only.effect, Shared::Same(Effect::Rainbow));
        assert_eq!(hub_only.mean, Brightness::new(100));
        let mut both = counted_samples();
        if let Some(lighting) = both.get_mut(DeviceId(1)).unwrap().lighting_mut() {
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

    /// Checks the accent: the hub's rainbow gives many colours, a solid colour gives that
    /// colour, and an unsupported device gives nothing lit.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn accent_follows_the_lights() {
        let mut list = crate::sample::devices().unwrap();
        assert_eq!(accent(&list, Pick::Device(DeviceId(1))), Accent::Many);
        if let Some(lighting) = list.get_mut(DeviceId(1)).unwrap().lighting_mut() {
            lighting.effect = Effect::Static;
        }
        assert_eq!(
            accent(&list, Pick::Device(DeviceId(1))),
            Accent::Lit(Rgb8::new(255, 122, 0))
        );
        assert_eq!(
            accent(&list, Pick::All),
            Accent::Lit(Rgb8::new(255, 122, 0))
        );
        assert_eq!(accent(&list, Pick::Device(DeviceId(3))), Accent::Unlit);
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
