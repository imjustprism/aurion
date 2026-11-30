//! The stage's drawings of the hardware: a fan as the part it is, and the stand-ins for a
//! device whose strips have no known length or that Aurion has no driver for.
//!
//! A fan is a rounded square frame with a screw at each corner, swept blades in two dark
//! greys round a hub, and two LED rings, the outer one and the hub's, drawn as continuous
//! bands lit segment by segment in the LEDs' colours, each with one flat darker step beside
//! it; nothing glows. The frame, screws, blades and hub never change, so the workspace paints
//! them; the bands change every frame, so the live layer paints them, with quads only, which
//! allocates nothing.

use std::f32::consts::TAU;

use aurion_core::Rgb8;
use gpui_kit::{Bounds, PathBuilder, Pixels, Point, Window, fill, outline, point, px, size};

use crate::colour;
use crate::leds::{self, Shown};
use crate::theme;

/// The frame's corner radius, a share of the fan's size.
const FRAME_RADIUS: f32 = 0.08;
/// Where a screw sits from the frame's corner, a share of the fan's size.
const SCREW_INSET: f32 = 0.075;
/// A screw's radius, a share of the fan's size.
const SCREW_RADIUS: f32 = 0.026;
/// The outer LED band: its radius and width, shares of the fan's size.
const OUTER_BAND: (f32, f32) = (0.405, 0.06);
/// The hub's LED band: its radius and width, shares of the fan's size.
const HUB_BAND: (f32, f32) = (0.19, 0.048);
/// The hub's disc radius, a share of the fan's size.
const HUB: f32 = 0.115;
/// How many blades a fan has.
const BLADES: u16 = 7;
/// Where the blades start and end, shares of the fan's size.
const BLADE_SPAN: (f32, f32) = (0.12, 0.37);
/// How far a dot of a band sits from the next, a share of the band's width.
const DOT_STEP: f32 = 0.2;
/// The fewest dots a band is drawn with.
const MIN_DOTS: usize = 24;
/// The darker step beside a band: its offset inward and width, shares of the band's width.
const STEP: (f32, f32) = (0.95, 0.5);
/// How much of an LED's colour the darker step keeps, out of 256.
const STEP_SHADE: u16 = 96;

/// Returns `(radius, angle)` from `centre` as a point, the angle clockwise from 12 o'clock.
fn polar(centre: Point<Pixels>, radius: f32, angle: f32) -> Point<Pixels> {
    centre + point(px(radius * angle.sin()), px(-(radius * angle.cos())))
}

/// Returns how many dots draw a band of `radius` and `width` as one continuous ring.
pub(crate) fn band_dots(radius: f32, width: f32) -> usize {
    let step = (width * DOT_STEP).max(1.);
    let dots = (TAU * radius / step).ceil();
    leds::whole(dots).max(MIN_DOTS)
}

/// Returns which of `leds` LEDs dot `dot` of `dots` shows: the LED whose segment of the ring
/// it falls in.
pub(crate) fn led_of(dot: usize, dots: usize, leds: usize) -> usize {
    dot.saturating_mul(leds) / dots.max(1)
}

/// Returns `led` as the flat darker step beside its band shows it.
pub(crate) fn shade(led: Rgb8) -> Rgb8 {
    let dim = |value: u8| {
        u8::try_from(u16::from(value).saturating_mul(STEP_SHADE) / 256).unwrap_or(u8::MAX)
    };
    Rgb8::new(dim(led.r), dim(led.g), dim(led.b))
}

/// How a band's dots take their LED's colour: as it is, or as the darker step.
type Tone = fn(Rgb8) -> Rgb8;

/// Paints one band of `radius` and `width` round `centre`, its dots in `leds`' colours, each
/// LED lighting its segment, or in the unlit colour when it is not shown lit.
fn paint_band(
    centre: Point<Pixels>,
    (radius, width): (f32, f32),
    (leds, shown, tone): (&[Rgb8], Shown, Tone),
    window: &mut Window,
) {
    let dots = band_dots(radius, width);
    let across = size(px(width), px(width));
    for dot in 0..dots {
        let angle = TAU * leds::count_f32(dot) / leds::count_f32(dots);
        let colour = match (shown, leds.get(led_of(dot, dots, leds.len()))) {
            (Shown::Lit, Some(led)) => tone(leds::displayed(*led)),
            (Shown::Lit, None) | (Shown::Outline, _) => theme::LED_OFF,
        };
        let bounds = Bounds::centered_at(polar(centre, radius, angle), across);
        window.paint_quad(fill(bounds, colour::to_hsla(colour)).corner_radii(px(width / 2.)));
    }
}

/// Returns `led` as it is.
const fn same(led: Rgb8) -> Rgb8 {
    led
}

/// Paints the two LED rings of a fan `fan` across centred at `centre`: the hub's `inner` and
/// the `outer` one, each with its darker step inward of it.
pub(crate) fn paint_rings(
    centre: Point<Pixels>,
    fan: f32,
    (inner, outer): (&[Rgb8], &[Rgb8]),
    shown: Shown,
    window: &mut Window,
) {
    for (leds, (radius, width)) in [(inner, HUB_BAND), (outer, OUTER_BAND)] {
        let (radius, width) = (fan * radius, fan * width);
        let step = (STEP.0.mul_add(-width, radius), width * STEP.1);
        paint_band(centre, step, (leds, shown, shade), window);
        paint_band(centre, (radius, width), (leds, shown, same), window);
    }
}

/// Paints a fan's blade `index` round `centre`, `fan` across, in its grey: the blades
/// alternate the two.
fn paint_blade(centre: Point<Pixels>, fan: f32, index: u16, window: &mut Window) {
    let start = TAU * f32::from(index) / f32::from(BLADES);
    let (near, far) = (fan * BLADE_SPAN.0, fan * BLADE_SPAN.1);
    let middle = f32::midpoint(near, far);
    let mut path = PathBuilder::fill();
    path.move_to(polar(centre, near, start));
    path.curve_to(
        polar(centre, far, start + 0.42),
        polar(centre, middle, start + 0.02),
    );
    path.line_to(polar(centre, far, start + 0.78));
    path.curve_to(
        polar(centre, near, start + 0.5),
        polar(centre, middle, start + 0.6),
    );
    path.close();
    let grey = if index.is_multiple_of(2) {
        theme::BLADE_DARK
    } else {
        theme::BLADE_LIGHT
    };
    if let Ok(path) = path.build() {
        window.paint_path(path, grey);
    }
}

/// Paints the parts of a fan `fan` across whose top left is `origin` that never change: its
/// frame, its four screws, its blades and its hub.
pub(crate) fn paint_body(origin: Point<Pixels>, fan: f32, window: &mut Window) {
    let bounds = Bounds::new(origin, size(px(fan), px(fan)));
    window.paint_quad(
        fill(bounds, theme::FAN_FRAME)
            .corner_radii(px(fan * FRAME_RADIUS))
            .border_widths(theme::HAIRLINE)
            .border_color(theme::FAN_EDGE),
    );
    let inset = fan * SCREW_INSET;
    let far = fan - inset;
    for (x, y) in [(inset, inset), (far, inset), (inset, far), (far, far)] {
        let screw = Bounds::centered_at(
            origin + point(px(x), px(y)),
            size(px(fan * SCREW_RADIUS * 2.), px(fan * SCREW_RADIUS * 2.)),
        );
        window.paint_quad(
            outline(screw, theme::FAN_EDGE, gpui_kit::BorderStyle::Solid)
                .corner_radii(px(fan * SCREW_RADIUS)),
        );
    }
    let centre = bounds.center();
    for index in 0..BLADES {
        paint_blade(centre, fan, index, window);
    }
    let hub = Bounds::centered_at(centre, size(px(fan * HUB * 2.), px(fan * HUB * 2.)));
    window.paint_quad(fill(hub, theme::FAN_HUB).corner_radii(px(fan * HUB)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks how many dots draw a band: enough that they overlap into one ring at the
    /// sizes the stage draws, and never fewer than 24.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_band_is_drawn_with_overlapping_dots() {
        assert_eq!(band_dots(55.08, 8.16), 213);
        assert_eq!(band_dots(4., 2.), 26);
        assert_eq!(band_dots(1., 1.), 24);
    }

    /// Checks which LED lights a dot: 16 LEDs over 64 dots light four dots each, in order,
    /// and the last dot belongs to the last LED.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn each_led_lights_its_segment() {
        assert_eq!(led_of(0, 64, 16), 0);
        assert_eq!(led_of(3, 64, 16), 0);
        assert_eq!(led_of(4, 64, 16), 1);
        assert_eq!(led_of(63, 64, 16), 15);
        assert_eq!(led_of(5, 0, 16), 80);
    }

    /// Checks the darker step's colour: 96 of 256 of each channel, so red stays red.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_step_is_a_darker_tone_of_the_led() {
        assert_eq!(shade(Rgb8::new(255, 128, 0)), Rgb8::new(95, 48, 0));
        assert_eq!(shade(Rgb8::new(10, 20, 30)), Rgb8::new(3, 7, 11));
    }
}
