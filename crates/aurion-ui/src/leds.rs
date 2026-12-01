//! Draws LEDs flat and crisp: a fan as a 1 px ring with a hub ring and two rings of solid dots,
//! a strip as a row of solid dots, a single-colour light as one flat bar. Nothing glows.
//!
//! A device's drawing is a slot of the live layer ([`crate::live`]): it reads the LED colours
//! from the shared model each time the layer paints, so it always shows the newest colours and
//! an animation frame repaints it without rebuilding the views around it.

use std::ops::Range;
use std::rc::Rc;

use aurion_core::Rgb8;
use aurion_proto::Device;
use gpui_kit::{App, BorderStyle, Bounds, Canvas, Pixels, Point, Window, fill, outline, px, size};

use crate::live::{self, Board, Change, Order};
use crate::{colour, theme};

/// The share of a fan's size an outer LED's diameter is.
pub(crate) const OUTER_DOT: f32 = 0.085;
/// The share of a fan's size an inner LED's diameter is.
pub(crate) const INNER_DOT: f32 = 0.075;
/// The share of a fan's size its hub ring's diameter is.
const HUB: f32 = 0.22;
/// Whether a drawing shows the LEDs' colours or only their outlines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// Each LED filled in its colour.
    Lit,
    /// Each LED outlined, because Aurion does not know its colour.
    Outline,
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

/// The narrowest cell a long strip on the Layout page is averaged into, in pixels.
pub(crate) const MIN_CELL: f32 = 2.;

/// Returns how many cells a strip of `count` LEDs is drawn as across `width` pixels: one per
/// LED while each gets [`MIN_CELL`], else as many [`MIN_CELL`] cells as fit, at least one.
pub(crate) fn strip_cells(count: usize, width: f32) -> usize {
    count.min(whole(width / MIN_CELL).max(1))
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

/// Paints the body and hub of one fan `fan` across centred at `centre`, as 1 px rings.
pub(crate) fn paint_fan_body(centre: Point<Pixels>, fan: f32, window: &mut Window) {
    ring(centre, fan, window);
    ring(centre, fan * HUB, window);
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
    device
        .ready_lighting()
        .map_or(Change::Still, |lighting| Change::of(lighting.effect))
}

/// Returns a slot on `live` that paints `device` into its bounds with `paint`, reading the
/// newest colours each time the layer paints; it paints nothing once the device is gone.
pub(crate) fn painter(
    live: &Board,
    device: &Device,
    paint: impl Fn(&Device, Bounds<Pixels>, &mut Window, &App) + 'static,
) -> Canvas<Order> {
    let id = device.id();
    live::slot(
        live,
        (change(device), Some(id)),
        Rc::new(move |list, _, bounds, window, cx| {
            if let Some(found) = list.get(id) {
                paint(found, bounds, window, cx);
            }
        }),
    )
}

/// Returns the live colour of unit `index` of `device`: its first LED, the one colour the
/// hardware shows for it, or the off colour when it has none.
pub(crate) fn unit_colour(device: &Device, index: usize) -> Rgb8 {
    device
        .zones()
        .get(index)
        .and_then(|zone| zone.leds().first().copied())
        .unwrap_or(theme::LED_OFF)
}

/// Returns a slot on `live` showing `device`'s live colour as a dot `diameter` across: its
/// first LED, or the off slot when it has none.
pub(crate) fn dot(live: &Board, device: &Device, diameter: Pixels) -> Canvas<Order> {
    let across = f32::from(diameter);
    painter(live, device, move |device, bounds, window, _| {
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

    /// Checks the Layout page's strip cells: a short strip keeps a cell per LED, a header of
    /// 1024 LEDs across 80 px becomes forty 2 px cells, and a strip with no LEDs none.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn long_strips_average_into_cells() {
        assert_eq!(strip_cells(10, 160.), 10);
        assert_eq!(strip_cells(1024, 80.), 40);
        assert_eq!(strip_cells(1024, 0.5), 1);
        assert_eq!(strip_cells(0, 80.), 0);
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
}
