//! The engine thread: renders every device's lighting from the model, reduces each device to
//! the one colour per unit its driver shows, and hands each frame to the device's mailbox.
//!
//! It renders at the drivers' rate while an effect moves and is parked while none does: a
//! still effect is rendered once per change of the state, then the thread waits for the next.

use std::sync::Arc;
use std::time::Duration;

use aurion_core::{Hz, Rgb8};
use aurion_drivers::{MAX_UNITS, UnitColours};
use aurion_engine::render::{Renderer, millis};
use aurion_hal::pacing::Stopwatch;
use aurion_proto::{Device, DeviceId, DeviceList};

use crate::mailbox::Mailbox;
use crate::model::Model;

/// How long the parked engine sleeps before it looks again on its own; a change or a stop
/// wakes it at once.
const IDLE_WAKE: Duration = Duration::from_secs(60);

/// One device the engine sends frames to.
#[derive(Debug)]
pub(crate) struct Output {
    /// The device.
    pub(crate) id: DeviceId,
    /// Its I/O thread's mailbox.
    pub(crate) mailbox: Arc<Mailbox>,
}

/// Returns the mean of `leds`, each channel rounded to the nearest step; black for none.
fn mean(leds: &[Rgb8]) -> Rgb8 {
    let count = u32::try_from(leds.len()).unwrap_or(u32::MAX).max(1);
    let sums = leds.iter().fold([0_u32; 3], |[r, g, b], led| {
        [
            r.saturating_add(u32::from(led.r)),
            g.saturating_add(u32::from(led.g)),
            b.saturating_add(u32::from(led.b)),
        ]
    });
    let channel = |sum: u32| u8::try_from(sum.saturating_add(count / 2) / count).unwrap_or(u8::MAX);
    let [r, g, b] = sums;
    Rgb8::new(channel(r), channel(g), channel(b))
}

/// Returns one colour per zone of `device`, the mean of the zone's rendered LEDs, or `None`
/// when it has more zones than a frame holds.
///
/// A device driven one colour per unit has one zone of one light per unit, placed where the
/// unit is, so its colour is the effect's colour at that place; a zone of several LEDs shows
/// their mean.
pub(crate) fn unit_colours(device: &Device) -> Option<UnitColours> {
    let mut colours = [Rgb8::BLACK; MAX_UNITS];
    let zones = device.zones();
    for (slot, zone) in colours.iter_mut().zip(zones) {
        *slot = mean(zone.leds());
    }
    UnitColours::new(colours.get(..zones.len())?)
}

/// Renders `list` at `at` and puts each output's ready device's unit colours in its mailbox.
///
/// A device that is not ready to light, faulted or not, gets nothing.
pub(crate) fn publish(
    renderer: &mut Renderer,
    (list, shown): (&mut DeviceList, &[DeviceId]),
    at: Duration,
    outputs: &[Output],
) {
    renderer.render(list, millis(at), shown);
    for output in outputs {
        let frame = list
            .get(output.id)
            .filter(|device| device.ready_lighting().is_some())
            .and_then(unit_colours);
        if let Some(frame) = frame {
            output.mailbox.publish(frame);
        }
    }
}

/// Returns whether any ready device of `list` runs an effect that moves.
fn animates(list: &DeviceList) -> bool {
    list.devices()
        .iter()
        .filter_map(Device::ready_lighting)
        .any(|lighting| lighting.effect.animates())
}

/// Returns every device id of `list`, sorted.
fn ids(list: &DeviceList) -> Vec<DeviceId> {
    let mut ids: Vec<DeviceId> = list.devices().iter().map(Device::id).collect();
    ids.sort_unstable();
    ids
}

/// Runs the engine until the model stops: a frame at once, then one per period at `rate`
/// while an effect moves, else one per change of the state.
pub(crate) fn run(model: &Model, outputs: &[Output], rate: Hz) {
    let clock = Stopwatch::start();
    let mut renderer = Renderer::default();
    let (mut version, mut list) = model.snapshot();
    let mut shown = ids(&list);
    loop {
        publish(&mut renderer, (&mut list, &shown), clock.elapsed(), outputs);
        let moving = animates(&list);
        let wait = if moving { rate.period() } else { IDLE_WAKE };
        let seen = loop {
            let seen = model.watch(version, wait);
            if seen.stopping || seen.list.is_some() || moving {
                break seen;
            }
        };
        if seen.stopping {
            return;
        }
        if let Some(changed) = seen.list {
            list = changed;
            version = seen.version;
            shown = ids(&list);
        }
    }
}

#[cfg(test)]
mod tests {
    use aurion_core::{Brightness, EffectKind, EffectParams, Lighting, StripLength, Topology};
    use aurion_drivers::UnitColours;
    use aurion_proto::{Control, DeviceKind, Fault, LedCount, Zone};

    use super::*;
    use crate::mailbox::Take;

    /// Returns a device `id` of zones of one light each, lit solid in `colour` at `percent`.
    fn units(id: u32, zones: usize, colour: Rgb8, percent: u8) -> Device {
        let lighting = Lighting {
            params: EffectParams {
                colour,
                ..EffectParams::for_effect(EffectKind::Solid)
            },
            brightness: Brightness::new(percent).unwrap_or(Brightness::FULL),
            ..Lighting::of(EffectKind::Solid)
        };
        (0..zones).fold(
            Device::new(
                DeviceId::new(id),
                "Units".to_owned(),
                "Test".to_owned(),
                DeviceKind::FanHub,
                Control::Driven(lighting),
            ),
            |device, zone| device.with_zone(Zone::new(format!("Port {zone}"), Topology::Single)),
        )
    }

    /// Checks the reduction: each zone's LEDs averaged per channel, rounded to the nearest
    /// step, one colour per zone in zone order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn each_zone_reduces_to_its_mean() {
        assert_eq!(
            mean(&[
                Rgb8::new(10, 200, 3),
                Rgb8::new(21, 100, 4),
                Rgb8::new(30, 0, 4)
            ]),
            Rgb8::new(20, 100, 4)
        );
        assert_eq!(
            mean(&[Rgb8::new(1, 0, 255), Rgb8::new(2, 0, 254)]),
            Rgb8::new(2, 0, 255)
        );
        assert_eq!(mean(&[]), Rgb8::BLACK);
        let strip = StripLength::unset(LedCount::clamped(10))
            .with_count(LedCount::clamped(2))
            .unwrap();
        let mut list = DeviceList::new(vec![
            units(1, 2, Rgb8::new(200, 100, 50), 50)
                .with_zone(Zone::new("Strip".to_owned(), Topology::Strip(strip))),
        ])
        .unwrap();
        Renderer::default().render(&mut list, millis(Duration::ZERO), &[DeviceId::new(1)]);
        let device = list.get(DeviceId::new(1)).unwrap();
        let half = Rgb8::new(100, 50, 25);
        assert_eq!(unit_colours(device), UnitColours::new(&[half, half, half]));
        let crowded = units(2, MAX_UNITS + 1, Rgb8::BLACK, 100);
        assert_eq!(unit_colours(&crowded), None);
    }

    /// Checks that a publish sends each ready output its unit colours, and nothing to a
    /// faulted device.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_ready_devices_get_frames() {
        let mut list = DeviceList::new(vec![
            units(1, 2, Rgb8::new(10, 20, 30), 100),
            units(2, 1, Rgb8::new(40, 50, 60), 100),
        ])
        .unwrap();
        list.fault(DeviceId::new(2), Fault::Lost, String::new())
            .unwrap();
        let outputs = [1, 2].map(|id| Output {
            id: DeviceId::new(id),
            mailbox: Arc::new(Mailbox::default()),
        });
        let shown = ids(&list);
        publish(
            &mut Renderer::default(),
            (&mut list, &shown),
            Duration::ZERO,
            &outputs,
        );
        let colour = Rgb8::new(10, 20, 30);
        assert_eq!(
            outputs[0].mailbox.take(),
            Take::Frame(UnitColours::new(&[colour, colour]).unwrap())
        );
        assert!(!outputs[1].mailbox.holds_frame());
    }
}
