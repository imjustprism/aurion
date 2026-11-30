//! Draws LEDs flat and crisp: a fan as a 1 px ring with a hub ring and two rings of solid dots,
//! a strip as a row of solid dots, a single-colour light as one flat bar. Nothing glows.
//!
//! A device's drawing is a slot of the live layer ([`crate::live`]): it reads the LED colours
//! from the shared model each time the layer paints, so it always shows the newest colours and
//! an animation frame repaints it without rebuilding the views around it.

use std::f32::consts::TAU;
use std::ops::Range;
use std::rc::Rc;

use aurion_core::Rgb8;
use aurion_proto::{Device, Status, Topology, Zone};
use gpui_kit::{
    BorderStyle, Bounds, Canvas, Pixels, Point, Window, fill, outline, point, px, size,
};

use crate::live::{self, Board, Change, Order};
use crate::{colour, theme};

/// The share of a fan's size its outer ring's LED centres sit at, from the centre.
const OUTER_RADIUS: f32 = 0.38;
/// The share of a fan's size an outer LED's diameter is.
const OUTER_DOT: f32 = 0.085;
/// The share of a fan's size its inner ring's LED centres sit at, from the centre.
const INNER_RADIUS: f32 = 0.22;
/// The share of a fan's size an inner LED's diameter is.
const INNER_DOT: f32 = 0.075;
/// The share of a fan's size its hub ring's diameter is.
const HUB: f32 = 0.22;
/// A strip dot's diameter.
pub(crate) const STRIP_DOT: f32 = 6.;
/// The distance from one strip dot to the next.
pub(crate) const STRIP_PITCH: f32 = 10.;

/// Whether a drawing shows the LEDs' colours or only their outlines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// Each LED filled in its colour.
    Lit,
    /// Each LED outlined, because Aurion does not know its colour.
    Outline,
}

/// How a strip of LEDs fits the width it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StripFit {
    /// Every LED as its own dot.
    Every,
    /// This many dots, each in the average colour of the LEDs it stands for.
    Averaged(usize),
}

/// Returns `count` as an `f32` for layout, holding it at `u16::MAX`.
pub(crate) fn count_f32(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// Returns the largest whole number of items not above `value`, for a non-negative `value`.
pub(crate) fn whole(value: f32) -> usize {
    (0..=usize::from(u16::MAX))
        .find(|step| count_f32(step.saturating_add(1)) > value)
        .unwrap_or(0)
}

/// Returns how a strip of `count` LEDs fits `width` pixels of dots at [`STRIP_PITCH`].
pub(crate) fn strip_fit(count: usize, width: f32) -> StripFit {
    let room = whole((width + STRIP_PITCH - STRIP_DOT) / STRIP_PITCH);
    if count <= room {
        StripFit::Every
    } else {
        StripFit::Averaged(room)
    }
}

/// Returns the LEDs cell `index` of `cells` stands for, out of `count`: each cell covers an
/// even share, earlier cells taking the shorter shares.
pub(crate) fn cell_span(index: usize, cells: usize, count: usize) -> Range<usize> {
    let cells = cells.max(1);
    let at = |cell: usize| cell.saturating_mul(count) / cells;
    at(index)..at(index.saturating_add(1))
}

/// Returns the average of `leds`, channel by channel, rounded down; black when there are none.
pub(crate) fn average(leds: &[Rgb8]) -> Rgb8 {
    let count = u32::try_from(leds.len()).unwrap_or(u32::MAX).max(1);
    let sum = |channel: fn(&Rgb8) -> u8| {
        let total: u32 = leds.iter().map(|led| u32::from(channel(led))).sum();
        u8::try_from(total / count).unwrap_or(u8::MAX)
    };
    Rgb8::new(sum(|led| led.r), sum(|led| led.g), sum(|led| led.b))
}

/// Returns the colour an LED of colour `led` is drawn in: as it is, or [`theme::LED_OFF`]
/// when every channel is darker, so an LED that is off still shows as a slot.
pub(crate) fn displayed(led: Rgb8) -> Rgb8 {
    let off = theme::LED_OFF;
    if led.r < off.r && led.g < off.g && led.b < off.b {
        off
    } else {
        led
    }
}

/// Returns where the centre of LED `index` of `count` on a ring of `radius` sits, relative to
/// the ring's centre: LED 0 at 12 o'clock, then clockwise, with y growing downward.
pub(crate) fn ring_offset(index: usize, count: usize, radius: f32) -> (f32, f32) {
    let angle = TAU * count_f32(index) / count_f32(count.max(1));
    (radius * angle.sin(), -(radius * angle.cos()))
}

/// Paints one LED of `diameter` centred at `centre`: a solid dot in its colour, or an outline
/// when its colour is not known.
pub(crate) fn paint_led(
    centre: Point<Pixels>,
    diameter: f32,
    led: Option<Rgb8>,
    window: &mut Window,
) {
    let bounds = Bounds::centered_at(centre, size(px(diameter), px(diameter)));
    let radius = px(diameter / 2.);
    window.paint_quad(match led {
        Some(led) => fill(bounds, colour::to_hsla(displayed(led))).corner_radii(radius),
        None => outline(bounds, theme::STAGE_LINE, BorderStyle::Solid).corner_radii(radius),
    });
}

/// Paints a circle `diameter` across centred at `centre` as a 1 px ring.
fn ring(centre: Point<Pixels>, diameter: f32, window: &mut Window) {
    let bounds = Bounds::centered_at(centre, size(px(diameter), px(diameter)));
    window.paint_quad(
        outline(bounds, theme::STAGE_LINE, BorderStyle::Solid).corner_radii(px(diameter / 2.)),
    );
}

/// Paints one fan `fan` across centred at `centre`: its body and hub as rings, then the inner
/// and outer rings of LEDs.
pub(crate) fn paint_fan(
    centre: Point<Pixels>,
    fan: f32,
    (inner, outer): (&[Rgb8], &[Rgb8]),
    shown: Shown,
    window: &mut Window,
) {
    ring(centre, fan, window);
    ring(centre, fan * HUB, window);
    for (leds, radius, dot) in [
        (inner, INNER_RADIUS, INNER_DOT),
        (outer, OUTER_RADIUS, OUTER_DOT),
    ] {
        for (index, led) in leds.iter().enumerate() {
            let (x, y) = ring_offset(index, leds.len(), fan * radius);
            let lit = match shown {
                Shown::Lit => Some(*led),
                Shown::Outline => None,
            };
            paint_led(centre + point(px(x), px(y)), fan * dot, lit, window);
        }
    }
}

/// Returns the fans of `zone` as (inner ring, outer ring) pairs, in order.
pub(crate) fn fans(zone: &Zone) -> impl Iterator<Item = (&[Rgb8], &[Rgb8])> {
    let split = match zone.topology() {
        Topology::Fans { inner, outer, .. } => {
            Some((inner.get(), inner.get().saturating_add(outer.get()).max(1)))
        }
        Topology::Strip(_) | Topology::Single => None,
    };
    let (inner, per_fan) = split.unwrap_or((0, usize::MAX));
    zone.leds()
        .chunks(per_fan)
        .filter(move |_| split.is_some())
        .map(move |fan| fan.split_at_checked(inner).unwrap_or((fan, &[])))
}

/// Paints `leds` as a row of solid dots whose left middle is `at`, fitted to `width`.
pub(crate) fn paint_strip(
    leds: &[Rgb8],
    at: Point<Pixels>,
    width: f32,
    shown: Shown,
    window: &mut Window,
) {
    let cells = match strip_fit(leds.len(), width) {
        StripFit::Every => leds.len(),
        StripFit::Averaged(cells) => cells,
    };
    for cell in 0..cells {
        let led = leds.get(cell_span(cell, cells, leds.len())).map(average);
        let lit = match shown {
            Shown::Lit => led,
            Shown::Outline => None,
        };
        let x = STRIP_PITCH.mul_add(count_f32(cell), STRIP_DOT / 2.);
        paint_led(at + point(px(x), px(0.)), STRIP_DOT, lit, window);
    }
}

/// Paints a single light as one flat bar filling `bounds`: in `led`, or outlined when its
/// colour is not known.
pub(crate) fn paint_bar(led: Option<Rgb8>, bounds: Bounds<Pixels>, window: &mut Window) {
    let radius = bounds.size.height / 2.;
    window.paint_quad(match led {
        Some(led) => fill(bounds, colour::to_hsla(displayed(led))).corner_radii(radius),
        None => outline(bounds, theme::STAGE_LINE, BorderStyle::Dashed).corner_radii(radius),
    });
}

/// Returns how `device`'s drawing changes: every frame while it lights an effect that moves.
pub(crate) fn change(device: &Device) -> Change {
    match (device.status(), device.lighting()) {
        (Status::Ready, Some(lighting)) => Change::of(lighting.effect),
        (Status::Ready | Status::NeedsSetup | Status::Unsupported, _) => Change::Still,
    }
}

/// Returns a slot on `live` that paints `device` into its bounds with `paint`, reading the
/// newest colours each time the layer paints; it paints nothing once the device is gone.
pub(crate) fn painter(
    live: &Board,
    device: &Device,
    paint: impl Fn(&Device, Bounds<Pixels>, &mut Window) + 'static,
) -> Canvas<Order> {
    let id = device.id();
    live::slot(
        live,
        change(device),
        Rc::new(move |list, _, bounds, window| {
            if let Some(found) = list.get(id) {
                paint(found, bounds, window);
            }
        }),
    )
}

/// Returns a slot on `live` showing `device`'s live colour as a dot `diameter` across: its
/// first LED, or the off slot when it has none.
pub(crate) fn dot(live: &Board, device: &Device, diameter: Pixels) -> Canvas<Order> {
    let across = f32::from(diameter);
    painter(live, device, move |device, bounds, window| {
        let led = device
            .zones()
            .iter()
            .find_map(|zone| zone.leds().first().copied())
            .unwrap_or(theme::LED_OFF);
        paint_led(bounds.center(), across, Some(led), window);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurion_proto::{FanCount, LedCount};

    /// Checks the strip fit: 10 px pitch with 6 px dots, so 25 dots take 246 px and more LEDs
    /// than fit are averaged into the dots that do.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn strips_fit_then_average() {
        assert_eq!(strip_fit(25, 246.), StripFit::Every);
        assert_eq!(strip_fit(26, 246.), StripFit::Averaged(25));
        assert_eq!(strip_fit(40, 100.), StripFit::Averaged(10));
        assert_eq!(strip_fit(0, 0.), StripFit::Every);
    }

    /// Checks that averaged cells split the LEDs evenly, cover each LED once, and that
    /// averaging keeps channels apart.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn cells_cover_every_led_once() {
        assert_eq!(cell_span(0, 3, 10), 0..3);
        assert_eq!(cell_span(1, 3, 10), 3..6);
        assert_eq!(cell_span(2, 3, 10), 6..10);
        let leds = [
            Rgb8::new(200, 0, 10),
            Rgb8::new(100, 50, 0),
            Rgb8::new(0, 1, 2),
        ];
        assert_eq!(average(&leds), Rgb8::new(100, 17, 4));
        assert_eq!(average(&[]), Rgb8::BLACK);
    }

    /// Checks that an LED darker than the off slot draws as the slot, and one with a brighter
    /// channel keeps its colour.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn dark_leds_stay_visible() {
        assert_eq!(displayed(Rgb8::BLACK), Rgb8::new(26, 26, 26));
        assert_eq!(displayed(Rgb8::new(25, 0, 12)), Rgb8::new(26, 26, 26));
        assert_eq!(displayed(Rgb8::new(80, 0, 0)), Rgb8::new(80, 0, 0));
    }

    /// Checks that a ring starts at 12 o'clock and runs clockwise: on a 12-LED ring of radius
    /// 10.5, LED 3 is at 3 o'clock and LED 6 at 6 o'clock.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn rings_start_at_the_top_and_turn_clockwise() {
        let close = |(x, y): (f32, f32), (ex, ey): (f32, f32)| {
            (x - ex).abs() < 1e-4 && (y - ey).abs() < 1e-4
        };
        assert!(close(ring_offset(0, 12, 10.5), (0., -10.5)));
        assert!(close(ring_offset(3, 12, 10.5), (10.5, 0.)));
        assert!(close(ring_offset(6, 12, 10.5), (0., 10.5)));
        assert!(close(ring_offset(2, 8, 5.), (5., 0.)));
    }

    /// Checks that a port of three fans splits into three fans of 8 inner and 12 outer LEDs,
    /// and a single light into none.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn fan_zones_split_into_rings() {
        let port = Zone::new(
            "P".to_owned(),
            Topology::Fans {
                fans: FanCount::clamped(3),
                inner: LedCount::clamped(8),
                outer: LedCount::clamped(12),
            },
        );
        let sizes: Vec<(usize, usize)> = fans(&port).map(|(i, o)| (i.len(), o.len())).collect();
        assert_eq!(sizes, vec![(8, 12), (8, 12), (8, 12)]);
        assert_eq!(
            fans(&Zone::new("S".to_owned(), Topology::Single)).count(),
            0
        );
    }
}
