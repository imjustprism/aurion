//! Renders each device's lighting into its LED colours through `aurion-engine`, standing in for
//! the service's engine thread until it exists. Nothing here allocates.

use std::time::Duration;

use aurion_core::{Along, LedCount, LedIndex, LedPos, Lighting, Millis, Rgb8};
use aurion_engine::{colour, spot};
use aurion_proto::Device;

/// Returns `elapsed` as the engine's whole milliseconds, held at the clock's last one.
pub(crate) fn millis(elapsed: Duration) -> Millis {
    Millis(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
}

/// Writes `device`'s lighting at time `at` into the LED colours of every zone, each LED placed
/// along its own ring or strip and numbered along the whole device; a device Aurion cannot
/// drive keeps its colours.
pub(crate) fn render(device: &mut Device, at: Millis) {
    let Some(lighting) = device.lighting() else {
        return;
    };
    let mut first = 0_u16;
    for zone in device.zones_mut() {
        let topology = zone.topology();
        for (place, led) in topology.places().zip(zone.leds_mut()) {
            let pos = LedPos {
                along: place.along,
                serial: LedIndex(first.saturating_add(place.serial.0)),
                room: None,
            };
            *led = colour(&lighting, at, spot(pos, lighting.run, None));
        }
        let count = topology.led_count().unwrap_or(0);
        first = first.saturating_add(u16::try_from(count).unwrap_or(u16::MAX));
    }
}

/// Writes `lighting` at time `at` into `leds` as one straight run, its LEDs numbered from
/// `first`, for previewing an effect away from any device.
pub(crate) fn preview(leds: &mut [Rgb8], lighting: &Lighting, at: Millis, first: u16) {
    let count = LedCount::clamped(u16::try_from(leds.len()).unwrap_or(u16::MAX));
    for (led, index) in leds.iter_mut().zip(0_u16..) {
        let Some(along) = Along::new(LedIndex(index), count) else {
            return;
        };
        let pos = LedPos {
            along,
            serial: LedIndex(first.saturating_add(index)),
            room: None,
        };
        *led = colour(lighting, at, spot(pos, lighting.run, None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurion_core::{Brightness, EffectKind, EffectParams, FanCount, Topology};
    use aurion_proto::{Control, DeviceId, DeviceKind, Zone};

    /// Returns a one-fan device with a 2-LED inner ring and a 4-LED outer ring, lit by
    /// `lighting`.
    fn fan(lighting: Lighting) -> Device {
        Device::new(
            DeviceId::new(1),
            "Fan".to_owned(),
            "Test".to_owned(),
            DeviceKind::FanHub,
            Control::Driven(lighting),
        )
        .with_zone(Zone::new(
            "Port 1".to_owned(),
            Topology::Fans {
                fans: FanCount::clamped(1),
                inner: LedCount::clamped(2),
                outer: LedCount::clamped(4),
            },
        ))
    }

    /// Returns `effect` in a colour whose channels all differ, at `percent` brightness.
    ///
    /// # Panics
    ///
    /// When `percent` is above 100.
    fn lighting(effect: EffectKind, percent: u8) -> Lighting {
        Lighting {
            params: EffectParams {
                colour: Rgb8::new(200, 100, 40),
                ..EffectParams::for_effect(effect)
            },
            brightness: Brightness::new(percent).unwrap(),
            ..Lighting::of(effect)
        }
    }

    /// Checks that a solid effect at half brightness halves each channel in order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn solid_applies_brightness_per_channel() {
        let mut device = fan(lighting(EffectKind::Solid, 50));
        render(&mut device, Millis(0));
        assert_eq!(device.zones()[0].leds(), &[Rgb8::new(100, 50, 20); 6]);
    }

    /// Checks that the rainbow starts each ring at red and spreads its hues along it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn rainbow_restarts_hue_on_each_ring() {
        let mut device = fan(lighting(EffectKind::Rainbow, 100));
        render(&mut device, Millis(0));
        let leds = device.zones()[0].leds();
        assert_eq!(leds[0], Rgb8::new(255, 0, 0));
        assert_eq!(leds[1], Rgb8::new(0, 255, 255));
        assert_eq!(leds[2], Rgb8::new(255, 0, 0));
        assert_eq!(leds[3], Rgb8::new(127, 255, 0));
    }

    /// Checks that a preview strip runs the effect along its own length: a gradient from its
    /// first colour to its second.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn previews_run_along_the_strip() {
        let mut leds = [Rgb8::BLACK; 2];
        let gradient = Lighting {
            params: EffectParams {
                colour: Rgb8::new(200, 100, 40),
                colour2: Rgb8::new(30, 160, 90),
                ..EffectParams::BASE
            },
            ..Lighting::of(EffectKind::Gradient)
        };
        preview(&mut leds, &gradient, Millis(0), 0);
        assert_eq!(leds, [Rgb8::new(200, 100, 40), Rgb8::new(143, 133, 70)]);
    }
}
