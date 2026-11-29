//! Renders a device's effect into its LED colours, standing in for the engine until it exists.
//!
//! Each colour is a pure function of the time, the LED's place in its zone and the device's
//! [`Lighting`]. All arithmetic is integer, so two renders at one time agree exactly.

use std::time::Duration;

use aurion_core::Rgb8;
use aurion_proto::{Device, Effect, Lighting, Topology};

/// Steps around the hue wheel: six sectors of 256.
const HUE_STEPS: u32 = 1536;
/// How long the rainbow takes to turn once around the wheel, in milliseconds.
const RAINBOW_PERIOD_MS: u64 = 6000;
/// How long one breath takes, in milliseconds.
const BREATH_PERIOD_MS: u64 = 4000;
/// How long the wave band takes to travel once along a ring or strip, in milliseconds.
const WAVE_PERIOD_MS: u64 = 2400;
/// The dimmest a breath gets, as a share of 256, so the LEDs never quite go out.
const BREATH_FLOOR: u32 = 20;
/// The dimmest the LEDs outside the wave band get, as a share of 256.
const WAVE_FLOOR: u32 = 40;

/// Writes `device`'s effect at time `at` into the LED colours of every zone; a device Aurion
/// cannot drive keeps its colours.
pub(crate) fn render(device: &mut Device, at: Duration) {
    let Some(lighting) = device.lighting() else {
        return;
    };
    let ms = u64::try_from(at.as_millis()).unwrap_or(u64::MAX);
    for zone in device.zones_mut() {
        match zone.topology() {
            Topology::Fans { inner, outer, .. } => {
                let per_fan = inner.get().saturating_add(outer.get());
                for fan in zone.leds_mut().chunks_mut(per_fan.max(1)) {
                    if let Some((inner_ring, outer_ring)) = fan.split_at_mut_checked(inner.get()) {
                        render_run(inner_ring, lighting, ms);
                        render_run(outer_ring, lighting, ms);
                    }
                }
            }
            Topology::Strip(_) | Topology::Single => render_run(zone.leds_mut(), lighting, ms),
        }
    }
}

/// Writes `lighting` at time `at` into `leds` as one straight strip, for previewing an effect.
pub(crate) fn preview(leds: &mut [Rgb8], lighting: Lighting, at: Duration) {
    render_run(
        leds,
        lighting,
        u64::try_from(at.as_millis()).unwrap_or(u64::MAX),
    );
}

/// Writes the effect at `ms` into one ring or strip, each LED placed by its index along it.
fn render_run(leds: &mut [Rgb8], lighting: Lighting, ms: u64) {
    let len = u32::try_from(leds.len()).unwrap_or(u32::MAX).max(1);
    for (led, index) in leds.iter_mut().zip(0_u32..) {
        let place = index.saturating_mul(HUE_STEPS) / len;
        *led = scale(
            colour_at(lighting, place, ms),
            u32::from(lighting.brightness.percent()),
            100,
        );
    }
}

/// Returns the effect's colour for an LED `place` steps of [`HUE_STEPS`] along its run.
fn colour_at(lighting: Lighting, place: u32, ms: u64) -> Rgb8 {
    match lighting.effect {
        Effect::Static => lighting.colour,
        Effect::Breathing => {
            let level = triangle(phase(ms, BREATH_PERIOD_MS));
            scale(
                lighting.colour,
                BREATH_FLOOR + level * (256 - BREATH_FLOOR) / 256,
                256,
            )
        }
        Effect::Rainbow => wheel(place.wrapping_add(phase(ms, RAINBOW_PERIOD_MS)) % HUE_STEPS),
        Effect::Wave => {
            let offset = place.wrapping_add(HUE_STEPS - phase(ms, WAVE_PERIOD_MS)) % HUE_STEPS;
            let level = triangle(offset);
            let lifted = level.saturating_mul(level) / 256;
            scale(
                lighting.colour,
                WAVE_FLOOR + lifted * (256 - WAVE_FLOOR) / 256,
                256,
            )
        }
    }
}

/// Returns how far `ms` is through a cycle of `period` ms, in steps of [`HUE_STEPS`].
fn phase(ms: u64, period: u64) -> u32 {
    let through = (ms % period).saturating_mul(u64::from(HUE_STEPS)) / period;
    u32::try_from(through).unwrap_or(0)
}

/// Returns a triangle wave over one cycle of [`HUE_STEPS`]: 0 at the ends, 256 in the middle.
fn triangle(step: u32) -> u32 {
    let half = HUE_STEPS / 2;
    let rising = if step < half {
        step
    } else {
        HUE_STEPS.saturating_sub(step)
    };
    rising.saturating_mul(256) / half
}

/// Returns the fully saturated colour at `hue` steps around the wheel, red at 0.
fn wheel(hue: u32) -> Rgb8 {
    let rise = channel(hue % 256);
    let fall = channel(255 - hue % 256);
    match hue / 256 {
        0 => Rgb8::new(255, rise, 0),
        1 => Rgb8::new(fall, 255, 0),
        2 => Rgb8::new(0, 255, rise),
        3 => Rgb8::new(0, fall, 255),
        4 => Rgb8::new(rise, 0, 255),
        _ => Rgb8::new(255, 0, fall),
    }
}

/// Returns `colour` with each channel times `numerator / denominator`.
fn scale(colour: Rgb8, numerator: u32, denominator: u32) -> Rgb8 {
    let part = |value: u8| channel(u32::from(value) * numerator / denominator.max(1));
    Rgb8::new(part(colour.r), part(colour.g), part(colour.b))
}

/// Returns `value` as a channel, holding it at 255 when it is above.
fn channel(value: u32) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurion_proto::{Brightness, Control, DeviceId, DeviceKind, FanCount, LedCount, Zone};

    /// Returns a one-fan device with a 2-LED inner ring and a 4-LED outer ring.
    fn fan(lighting: Lighting) -> Device {
        Device::new(
            DeviceId(1),
            "Fan".to_owned(),
            "Test".to_owned(),
            DeviceKind::FanHub,
            Control::Driven(lighting),
        )
        .with_zone(Zone::new(
            "Port 1".to_owned(),
            Topology::Fans {
                fans: FanCount(1),
                inner: LedCount(2),
                outer: LedCount(4),
            },
        ))
    }

    /// Returns the lighting `effect` in a colour whose channels all differ.
    ///
    /// # Panics
    ///
    /// When `brightness` is above 100.
    fn lighting(effect: Effect, brightness: u8) -> Lighting {
        Lighting {
            effect,
            colour: Rgb8::new(200, 100, 40),
            brightness: Brightness::new(brightness).unwrap(),
        }
    }

    /// Checks that a static effect at half brightness halves each channel in order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn static_applies_brightness_per_channel() {
        let mut device = fan(lighting(Effect::Static, 50));
        render(&mut device, Duration::ZERO);
        assert_eq!(device.zones()[0].leds(), &[Rgb8::new(100, 50, 20); 6]);
    }

    /// Checks that the rainbow starts each ring at red and spreads hues along it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn rainbow_restarts_hue_on_each_ring() {
        let mut device = fan(lighting(Effect::Rainbow, 100));
        render(&mut device, Duration::ZERO);
        let leds = device.zones()[0].leds();
        assert_eq!(leds[0], Rgb8::new(255, 0, 0));
        assert_eq!(leds[1], Rgb8::new(0, 255, 255));
        assert_eq!(leds[2], Rgb8::new(255, 0, 0));
        assert_eq!(leds[3], Rgb8::new(127, 255, 0));
    }

    /// Checks that breathing is dimmest at the start of a breath and full at its middle.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn breathing_peaks_mid_breath() {
        let mut device = fan(lighting(Effect::Breathing, 100));
        render(&mut device, Duration::ZERO);
        assert_eq!(device.zones()[0].leds()[0], Rgb8::new(15, 7, 3));
        render(&mut device, Duration::from_millis(BREATH_PERIOD_MS / 2));
        assert_eq!(device.zones()[0].leds()[0], Rgb8::new(200, 100, 40));
    }
}
