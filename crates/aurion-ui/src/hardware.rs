//! The stage's drawings of the hardware: a fan as the part it is.
//!
//! A fan is a rounded square frame with a screw at each corner, swept blades in two dark
//! greys round a hub, and two LED rings, the outer one and the hub's, each a continuous band
//! lit segment by segment in the LEDs' colours with a flat darker step on its inner edge;
//! nothing glows. The frame, screws, blades and hub never change, so the workspace paints
//! them; the rings change every frame, so the live layer paints them, one sprite per LED
//! ([`crate::rings`]), which allocates nothing.

use std::f32::consts::TAU;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use aurion_core::Rgb8;
use gpui_kit::{
    App, Bounds, Hsla, Pixels, Point, SharedString, TransformationMatrix, Window, fill, outline,
    point, px, size,
};

use crate::colour;
use crate::leds;
use crate::rings::{Ring, RingArt};
use crate::theme;

/// The frame's corner radius, a share of the fan's size.
const FRAME_RADIUS: f32 = 0.08;
/// Where a screw sits from the frame's corner, a share of the fan's size.
const SCREW_INSET: f32 = 0.075;
/// A screw's radius, a share of the fan's size.
const SCREW_RADIUS: f32 = 0.026;
/// The hub's disc radius, a share of the fan's size.
const HUB: f32 = 0.115;
/// How many blades a fan has.
const BLADES: u16 = 7;
/// Where the blades start and end, shares of the fan's size.
const BLADE_SPAN: (f32, f32) = (0.12, 0.37);
/// The blade pictures' units across a fan.
const UNITS: f32 = 1000.;

/// Whether a picture failed to paint, so the failure is reported once, not every frame.
static PAINT_FAILED: AtomicBool = AtomicBool::new(false);

/// Paints the picture `key` of `svg` in `bounds`, turned by `turn`, in `colour`; a failure is
/// reported once.
fn paint_picture(
    (key, svg): (&SharedString, &[u8]),
    (bounds, turn): (Bounds<Pixels>, TransformationMatrix),
    colour: Hsla,
    window: &mut Window,
    cx: &App,
) {
    if let Err(error) = window.paint_svg(bounds, key.clone(), Some(svg), turn, colour, cx)
        && !PAINT_FAILED.swap(true, Ordering::Relaxed)
    {
        crate::report(&format!("could not paint the fan picture {key}: {error}"));
    }
}

/// The drawings of a fan's two rings for its LED counts, built once per layout.
#[derive(Clone, Debug)]
pub(crate) struct FanArt {
    /// The hub's ring, if it has LEDs.
    hub: Option<RingArt>,
    /// The outer ring, if it has LEDs.
    outer: Option<RingArt>,
}

impl FanArt {
    /// Returns the drawings for a fan of `inner` hub LEDs and `outer` outer LEDs.
    pub(crate) fn new(inner: usize, outer: usize) -> Self {
        Self {
            hub: RingArt::new(Ring::Hub, inner),
            outer: RingArt::new(Ring::Outer, outer),
        }
    }

    /// Returns whether these are the drawings for `inner` and `outer` LEDs.
    pub(crate) fn fits(&self, inner: usize, outer: usize) -> bool {
        self.hub.as_ref().map_or(0, RingArt::leds) == inner
            && self.outer.as_ref().map_or(0, RingArt::leds) == outer
    }
}

/// Paints the two LED rings of a fan `fan` across centred at `centre` with `art`: each LED of
/// the hub's `inner` and the `outer` ones as its segment, in its colour.
pub(crate) fn paint_rings(
    (centre, fan): (Point<Pixels>, f32),
    (inner, outer): (&[Rgb8], &[Rgb8]),
    art: &FanArt,
    window: &mut Window,
    cx: &App,
) {
    let scale = window.scale_factor();
    for (leds, ring) in [(inner, &art.hub), (outer, &art.outer)] {
        let Some(ring) = ring else {
            continue;
        };
        ring.place((centre, fan), scale, |k, bounds, turn| {
            let led = leds.get(k).copied().unwrap_or(theme::LED_OFF);
            let colour = colour::to_hsla(leds::displayed(led));
            paint_picture((&ring.key, &ring.svg), (bounds, turn), colour, window, cx);
        });
    }
}

/// Returns the point `radius` from (500, 500) at `angle` radians clockwise from 12 o'clock, in
/// the blade pictures' units, as SVG.
fn blade_point(radius: f32, angle: f32) -> String {
    let half = UNITS / 2.;
    format!(
        "{:.1} {:.1}",
        (radius * UNITS).mul_add(angle.sin(), half),
        (radius * UNITS).mul_add(-angle.cos(), half)
    )
}

/// Returns the SVG of the fan's blades whose index has `parity`, every other one from the
/// first or the second, as swept shapes between [`BLADE_SPAN`].
fn blades_svg(parity: u16) -> Vec<u8> {
    let (near, far) = BLADE_SPAN;
    let middle = f32::midpoint(near, far);
    let blades = (0..BLADES)
        .filter(|index| index % 2 == parity)
        .map(|index| {
            let start = TAU * f32::from(index) / f32::from(BLADES);
            format!(
                "<path fill=\"#fff\" d=\"M{} Q{} {} L{} Q{} {} Z\"/>",
                blade_point(near, start),
                blade_point(middle, start + 0.02),
                blade_point(far, start + 0.42),
                blade_point(far, start + 0.78),
                blade_point(middle, start + 0.6),
                blade_point(near, start + 0.5),
            )
        })
        .collect::<Vec<_>>()
        .concat();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {UNITS} {UNITS}\">{blades}</svg>"
    )
    .into_bytes()
}

/// The blade pictures: the blades of even index, then those of odd index.
static BLADE_SVGS: LazyLock<[Vec<u8>; 2]> = LazyLock::new(|| [blades_svg(0), blades_svg(1)]);
/// The blade pictures' keys in the window's sprite atlas.
const BLADE_KEYS: [SharedString; 2] = [
    SharedString::new_static("aurion/blades/0"),
    SharedString::new_static("aurion/blades/1"),
];

/// Paints the parts of a fan `fan` across whose top left is `origin` that never change: its
/// frame, its four screws, its blades in their two greys and its hub.
pub(crate) fn paint_body(origin: Point<Pixels>, fan: f32, window: &mut Window, cx: &App) {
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
    let greys = [theme::BLADE_DARK, theme::BLADE_LIGHT];
    for ((key, svg), grey) in BLADE_KEYS.iter().zip(BLADE_SVGS.iter()).zip(greys) {
        let place = (bounds, TransformationMatrix::unit());
        paint_picture((key, svg.as_slice()), place, Hsla::from(grey), window, cx);
    }
    let centre = bounds.center();
    let hub = Bounds::centered_at(centre, size(px(fan * HUB * 2.), px(fan * HUB * 2.)));
    window.paint_quad(fill(hub, theme::FAN_HUB).corner_radii(px(fan * HUB)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the blade pictures: the four blades of even index, the first at 12 o'clock, and
    /// the three between, each a closed swept shape.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_blades_alternate_between_two_pictures() {
        let first = String::from_utf8(blades_svg(0)).unwrap();
        let second = String::from_utf8(blades_svg(1)).unwrap();
        assert_eq!(first.matches("<path").count(), 4);
        assert_eq!(second.matches("<path").count(), 3);
        assert!(first.contains("d=\"M500.0 380.0 Q"));
        assert_eq!(first.matches(" Z").count(), 4);
    }

    /// Checks that a fan's drawings know the counts they were built for.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_fans_drawings_fit_their_counts() {
        let art = FanArt::new(8, 12);
        assert!(art.fits(8, 12));
        assert!(!art.fits(12, 8));
        assert!(FanArt::new(0, 0).fits(0, 0));
    }
}
