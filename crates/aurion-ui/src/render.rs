//! Renders each device's lighting into its LED colours through `aurion-engine`, standing in for
//! the service's engine thread until it exists. Nothing here allocates.

use std::time::Duration;

use aurion_core::layout::{Lanes, led_offset};
use aurion_core::{Along, LedCount, LedIndex, LedPos, Lighting, Millis, Rgb8, RoomPoint};
use aurion_engine::{RoomSpan, colour, spot};
use aurion_proto::{DeviceList, DeviceMut, Zone};

/// Returns `elapsed` as the engine's whole milliseconds, held at the clock's last one.
pub(crate) fn millis(elapsed: Duration) -> Millis {
    Millis(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
}

/// Returns the box the whole-layout effects run across: around every ready device's box at
/// its place, or `None` when no ready device has one.
pub(crate) fn span(list: &DeviceList) -> Option<RoomSpan> {
    RoomSpan::of(
        list.devices()
            .iter()
            .filter(|device| device.ready_lighting().is_some())
            .filter_map(|device| Some((device.place()?, device.footprint())))
            .flat_map(|(at, size)| {
                [
                    at,
                    RoomPoint::new(
                        at.x.saturating_add(size.width()),
                        at.y.saturating_add(size.height()),
                    ),
                ]
            }),
    )
}

/// Writes `device`'s lighting at time `at` into the LED colours of every zone.
///
/// A device that is not ready to light (Aurion cannot drive it, or it needs its LED counts)
/// keeps its colours, off, as the stage and the Layout page draw it unlit.
///
/// Each LED sits along its own ring or strip, is numbered along the whole device, and sits in
/// the layout at its device's place plus its offset in the device's box; `span` is the box the
/// whole-layout effects run across.
pub(crate) fn render(device: &mut DeviceMut<'_>, at: Millis, span: Option<RoomSpan>) {
    let Some(lighting) = device.ready_lighting() else {
        return;
    };
    let origin = device.place();
    let mut lanes = Lanes::new(device.zones().iter().map(Zone::topology));
    let mut first = 0_u16;
    for (topology, leds) in device.leds_mut() {
        let lane = lanes.next_lane(topology);
        for (place, led) in topology.places().zip(leds.iter_mut()) {
            let room = origin.map(|origin| {
                let offset = led_offset(lane, place);
                RoomPoint::new(
                    origin.x.saturating_add(offset.x),
                    origin.y.saturating_add(offset.y),
                )
            });
            let pos = LedPos {
                along: place.along,
                serial: LedIndex(first.saturating_add(place.serial.0)),
                room,
            };
            *led = colour(&lighting, at, spot(pos, lighting.run, span));
        }
        let count = topology.led_count().unwrap_or(0);
        first = first.saturating_add(u16::try_from(count).unwrap_or(u16::MAX));
    }
}

/// Writes every device's lighting at time `at` into its LED colours, as the service's engine
/// thread will.
pub(crate) fn render_all(list: &mut DeviceList, at: Millis) {
    let span = span(list);
    for mut device in list.devices_mut() {
        render(&mut device, at, span);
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
    use aurion_proto::{Control, Device, DeviceId, DeviceKind, Zone};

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

    /// Returns `device` with its lighting rendered at time 0 across `span`, as a list renders
    /// it.
    ///
    /// # Panics
    ///
    /// Never: a list of one device has no duplicate id.
    fn rendered(device: Device, span: Option<RoomSpan>) -> Device {
        let mut list = DeviceList::new(vec![device]).unwrap();
        for mut each in list.devices_mut() {
            render(&mut each, Millis(0), span);
        }
        list.devices()[0].clone()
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

    /// Checks that a device that needs its LED counts is not lit: its single light stays off
    /// under a solid colour, as the stage and the Layout page draw it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_device_that_needs_setup_stays_off() {
        let unset = aurion_core::StripLength::unset(LedCount::clamped(20));
        let board = Device::new(
            DeviceId::new(2),
            "Board".to_owned(),
            "Test".to_owned(),
            DeviceKind::Motherboard,
            Control::Driven(lighting(EffectKind::Solid, 100)),
        )
        .with_zone(Zone::new("Header".to_owned(), Topology::Strip(unset)))
        .with_zone(Zone::new("Logo".to_owned(), Topology::Single));
        let device = rendered(board, None);
        assert_eq!(device.zones()[1].leds(), &[Rgb8::BLACK]);
    }

    /// Checks that a solid effect at half brightness halves each channel in order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn solid_applies_brightness_per_channel() {
        let device = rendered(fan(lighting(EffectKind::Solid, 50)), None);
        assert_eq!(device.zones()[0].leds(), &[Rgb8::new(100, 50, 20); 6]);
    }

    /// Checks that the rainbow starts each ring at red and spreads its hues along it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn rainbow_restarts_hue_on_each_ring() {
        let device = rendered(fan(lighting(EffectKind::Rainbow, 100)), None);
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

    /// Returns a device with one strip of four LEDs placed at `x`, lit by a gradient from red
    /// to blue run across `run`.
    ///
    /// # Panics
    ///
    /// Never: four LEDs fit a 1024 header.
    fn strip_at(id: u32, x: i32, run: aurion_core::RunAcross) -> Device {
        let length = aurion_core::StripLength::unset(LedCount::clamped(1024))
            .with_count(LedCount::clamped(4))
            .unwrap();
        let gradient = Lighting {
            params: EffectParams {
                colour: Rgb8::new(255, 0, 0),
                colour2: Rgb8::new(0, 0, 255),
                ..EffectParams::BASE
            },
            run,
            ..Lighting::of(EffectKind::Gradient)
        };
        Device::new(
            DeviceId::new(id),
            "Strip".to_owned(),
            "Test".to_owned(),
            DeviceKind::Motherboard,
            Control::Driven(gradient),
        )
        .with_zone(Zone::new("Header 1".to_owned(), Topology::Strip(length)))
        .with_place(RoomPoint::new(x, 0))
    }

    /// Checks a gradient across the whole layout against one along each device.
    ///
    /// Two strips side by side, 160 units wide and 200 apart, share one gradient from red at
    /// the left strip's first LED to blue at the right strip's last; along each device each
    /// strip runs the whole gradient.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn whole_layout_runs_across_devices() {
        use aurion_core::RunAcross;
        let mut list = DeviceList::new(vec![
            strip_at(1, 0, RunAcross::WholeLayout),
            strip_at(2, 200, RunAcross::WholeLayout),
        ])
        .unwrap();
        let span = span(&list);
        for mut device in list.devices_mut() {
            render(&mut device, Millis(0), span);
        }
        let left = list.get(DeviceId::new(1)).unwrap().zones()[0]
            .leds()
            .to_vec();
        let right = list.get(DeviceId::new(2)).unwrap().zones()[0]
            .leds()
            .to_vec();
        assert_eq!(left[0], Rgb8::new(248, 0, 60));
        assert_eq!(right[3], Rgb8::new(60, 0, 248));
        let alone = rendered(strip_at(3, 200, RunAcross::EachDevice), span);
        assert_eq!(alone.zones()[0].leds()[0], Rgb8::new(255, 0, 0));
    }
}
