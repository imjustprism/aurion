//! Renders each device's lighting into its LED colours through `aurion-engine`, standing in for
//! the service's engine thread until it exists.
//!
//! Where each LED sits as an effect sees it (its [`Spot`]) depends only on the layout, so it is
//! worked out when a device's place, zones or run change and kept; a frame then works out what
//! each lighting shares at its time once and each LED's colour from its kept spot. Nothing is
//! allocated while the layout stays as it is.

use std::time::Duration;

use aurion_core::layout::Lanes;
use aurion_core::{
    DeviceSerial, LedCount, LedPos, Lighting, Millis, Rgb8, RoomPoint, RunAcross, Topology,
};
use aurion_engine::{Frame, RoomSpan, Spot, run_spots, spot};
use aurion_proto::{Device, DeviceId, DeviceList, Zone};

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

/// The spots of one device's LEDs, and the layout they were worked out for.
#[derive(Debug, Default)]
struct Kept {
    /// The device.
    id: Option<DeviceId>,
    /// Its place.
    place: Option<RoomPoint>,
    /// What its effect ran across.
    run: Option<RunAcross>,
    /// The box the whole-layout effects ran across.
    span: Option<RoomSpan>,
    /// Its zones' topologies, in order.
    topologies: Vec<Topology>,
    /// Each LED's spot, in the order its colours are held over every zone.
    spots: Vec<Spot>,
}

impl Kept {
    /// Works the spots of `device` out again when its layout, `run` or `span` changed since
    /// they last were; otherwise keeps them as they are.
    ///
    /// Each LED sits along its own ring or strip, is numbered along the whole device, and sits
    /// in the layout at its device's place plus its offset in the device's box.
    fn refresh(&mut self, device: &Device, run: RunAcross, span: Option<RoomSpan>) {
        let topologies = device.zones().iter().map(Zone::topology);
        let same = self.id == Some(device.id())
            && self.place == device.place()
            && self.run == Some(run)
            && self.span == span
            && self.topologies.iter().copied().eq(topologies.clone());
        if same {
            return;
        }
        self.topologies.clear();
        self.topologies.extend(topologies);
        (self.id, self.place, self.run, self.span) =
            (Some(device.id()), device.place(), Some(run), span);
        self.spots.clear();
        let origin = device.place();
        let mut lanes = Lanes::new(self.topologies.iter().copied());
        let mut first = DeviceSerial(0);
        for topology in &self.topologies {
            for (place, offset) in lanes.next_lane(*topology).leds() {
                let room = origin.map(|origin| {
                    RoomPoint::new(
                        origin.x.saturating_add(offset.x),
                        origin.y.saturating_add(offset.y),
                    )
                });
                let pos = LedPos {
                    along: place.along,
                    serial: place.serial.on_device(first),
                    room,
                };
                self.spots.push(spot(pos, run, span));
            }
            first = first.after(topology.led_count().unwrap_or(0));
        }
    }
}

/// Renders devices' lighting frame after frame, keeping each device's spots between frames.
#[derive(Debug, Default)]
pub(crate) struct Renderer {
    /// The kept spots, one entry per device of the list in its order.
    devices: Vec<Kept>,
}

impl Renderer {
    /// Writes the lighting at time `at` of each device of `list` that `shown` names into its
    /// LED colours, as the service's engine thread will; `shown` is sorted.
    ///
    /// A device that is not ready to light (Aurion cannot drive it, or it needs its LED
    /// counts) keeps its colours, off, as the stage and the Layout page draw it unlit.
    pub(crate) fn render(&mut self, list: &mut DeviceList, at: Millis, shown: &[DeviceId]) {
        let span = span(list);
        self.devices
            .resize_with(list.devices().len(), Kept::default);
        for (mut device, kept) in list.devices_mut().zip(self.devices.iter_mut()) {
            if shown.binary_search(&device.id()).is_err() {
                continue;
            }
            let Some(lighting) = device.ready_lighting() else {
                continue;
            };
            kept.refresh(&device, lighting.run, span);
            let frame = Frame::new(&lighting, at);
            let mut spots = kept.spots.iter();
            for (_, leds) in device.leds_mut() {
                for (led, spot) in leds.iter_mut().zip(spots.by_ref()) {
                    *led = frame.colour(*spot);
                }
            }
        }
    }
}

/// Writes `lighting` at time `at` into `leds` as one straight run, its LEDs numbered from
/// `first`, for previewing an effect away from any device.
pub(crate) fn preview(leds: &mut [Rgb8], lighting: &Lighting, at: Millis, first: u16) {
    let count = LedCount::clamped(u16::try_from(leds.len()).unwrap_or(u16::MAX));
    let frame = Frame::new(lighting, at);
    let spots = run_spots(count, DeviceSerial(first), lighting.run);
    for (led, spot) in leds.iter_mut().zip(spots) {
        *led = frame.colour(spot);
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

    /// Returns `device` with its lighting rendered at time 0, as a list renders it.
    ///
    /// # Panics
    ///
    /// Never: a list of one device has no duplicate id.
    fn rendered(device: Device) -> Device {
        let id = device.id();
        let mut list = DeviceList::new(vec![device]).unwrap();
        Renderer::default().render(&mut list, Millis(0), &[id]);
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
        let device = rendered(board);
        assert_eq!(device.zones()[1].leds(), &[Rgb8::BLACK]);
    }

    /// Checks that a solid effect at half brightness halves each channel in order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn solid_applies_brightness_per_channel() {
        let device = rendered(fan(lighting(EffectKind::Solid, 50)));
        assert_eq!(device.zones()[0].leds(), &[Rgb8::new(100, 50, 20); 6]);
    }

    /// Checks that the rainbow starts each ring at red and spreads its hues along it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn rainbow_restarts_hue_on_each_ring() {
        let device = rendered(fan(lighting(EffectKind::Rainbow, 100)));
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
    fn strip_at(id: u32, x: i32, run: RunAcross) -> Device {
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
        let mut list = DeviceList::new(vec![
            strip_at(1, 0, RunAcross::WholeLayout),
            strip_at(2, 200, RunAcross::WholeLayout),
        ])
        .unwrap();
        let mut renderer = Renderer::default();
        let both = [DeviceId::new(1), DeviceId::new(2)];
        renderer.render(&mut list, Millis(0), &both);
        let leds = |of: &DeviceList, id: u32| {
            of.get(DeviceId::new(id)).unwrap().zones()[0]
                .leds()
                .to_vec()
        };
        assert_eq!(leds(&list, 1)[0], Rgb8::new(248, 0, 60));
        assert_eq!(leds(&list, 2)[3], Rgb8::new(60, 0, 248));
        let alone = rendered(strip_at(3, 200, RunAcross::EachDevice));
        assert_eq!(alone.zones()[0].leds()[0], Rgb8::new(255, 0, 0));
        list.apply(&aurion_proto::Command::SetLayoutPosition {
            device: DeviceId::new(2),
            at: RoomPoint::new(0, 0),
        })
        .unwrap();
        renderer.render(&mut list, Millis(0), &both);
        assert_eq!(leds(&list, 2), leds(&list, 1));
        assert_ne!(leds(&list, 2)[3], Rgb8::new(60, 0, 248));
    }

    /// Checks that only the devices named are rendered: a device left out keeps its colours.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_shown_devices_are_rendered() {
        let mut list = DeviceList::new(vec![
            strip_at(1, 0, RunAcross::EachDevice),
            strip_at(2, 200, RunAcross::EachDevice),
        ])
        .unwrap();
        Renderer::default().render(&mut list, Millis(0), &[DeviceId::new(2)]);
        let first = |id: u32| list.get(DeviceId::new(id)).unwrap().zones()[0].leds()[0];
        assert_eq!(first(1), Rgb8::BLACK);
        assert_eq!(first(2), Rgb8::new(255, 0, 0));
    }
}
