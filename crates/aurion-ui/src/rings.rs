//! The drawing of a fan's two LED rings: one picture of LED 0's segment per ring, and the turn
//! that puts a copy of it at each LED.
//!
//! LED `k` of `n` on a ring is centred `k / n` of a turn clockwise from 12 o'clock, at the
//! ring's radius from [`aurion_core::layout`], as the layout and the engine place it, and fills
//! a `1 / n` turn of the band. Its darker step, on the band's inner edge, is part of the same
//! picture at [`STEP_ALPHA`] of the LED's colour, so an LED is one primitive. The picture is an
//! SVG in thousandths of the fan, the same at every size; the window rasterises it once per
//! size and reuses it every frame.
//!
//! This module uses no other module of the app, so `benches/rings.rs` times it as it is.

use std::f32::consts::{PI, TAU};

use aurion_core::layout::{FAN, INNER_RADIUS, OUTER_RADIUS};
use gpui_kit::{
    Bounds, Pixels, Point, ScaledPixels, SharedString, TransformationMatrix, point, px, size,
};

/// The SVG's units across a fan.
const UNITS: f32 = 1000.;
/// The width of the hub's band, a share of the fan.
const HUB_WIDTH: f32 = 0.048;
/// The width of the outer band, a share of the fan.
const OUTER_WIDTH: f32 = 0.06;
/// The darker step's width inward of a band, a share of the band's width.
const STEP_WIDTH: f32 = 0.4;
/// How much of an LED's colour its darker step shows over the dark fan: 96 of 256.
pub(crate) const STEP_ALPHA: f32 = 0.375;
/// How far a segment reaches past its end under the next one, a share of the fan along the
/// ring, so neighbours overlap and no seam shows between them.
const SEAM: f32 = 0.004;
/// The margin round a segment's box, a share of the fan, so its smoothed edge is not cut.
const MARGIN: f32 = 0.004;

/// One of a fan's two LED rings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ring {
    /// The ring round the hub, the zone's inner LEDs.
    Hub,
    /// The ring at the frame's edge, the zone's outer LEDs.
    Outer,
}

impl Ring {
    /// Returns the band's radius and width, shares of the fan: the radius is the layout's.
    fn band(self) -> (f32, f32) {
        let share = |units: i32| {
            let fan = f32::from(i16::try_from(FAN).unwrap_or(1));
            f32::from(i16::try_from(units).unwrap_or(0)) / fan
        };
        match self {
            Self::Hub => (share(INNER_RADIUS), HUB_WIDTH),
            Self::Outer => (share(OUTER_RADIUS), OUTER_WIDTH),
        }
    }

    /// Returns the ring's name in a picture's key.
    const fn word(self) -> &'static str {
        match self {
            Self::Hub => "hub",
            Self::Outer => "outer",
        }
    }
}

/// Returns `count` as an `f32`, saturating at `u16::MAX`.
fn real(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// Returns the turns LED `k` of `leds` covers, from and to, clockwise from 12 o'clock: centred
/// on `k / leds`, so LED 0 runs from just before a full turn to just after it.
pub(crate) fn segment(k: usize, leds: usize) -> (f32, f32) {
    let width = 1. / real(leds.max(1));
    let centre = real(k) * width;
    (centre - width / 2., centre + width / 2.)
}

/// Returns the point `radius` from the centre at `angle` radians clockwise from 12 o'clock.
fn polar(radius: f32, angle: f32) -> (f32, f32) {
    (radius * angle.sin(), -(radius * angle.cos()))
}

/// One ring's drawing for its number of LEDs.
#[derive(Clone, Debug)]
pub(crate) struct RingArt {
    /// The picture's key in the window's sprite atlas, unique to the ring and its LED count.
    pub(crate) key: SharedString,
    /// The picture of LED 0's segment, as SVG.
    pub(crate) svg: Vec<u8>,
    /// The top-left of the picture's box from the fan's centre, shares of the fan.
    corner: (f32, f32),
    /// The size of the picture's box, shares of the fan.
    extent: (f32, f32),
    /// Each LED's turn from LED 0, as its cosine and sine.
    turns: Vec<(f32, f32)>,
}

impl RingArt {
    /// Returns the drawing of `ring` with `leds` LEDs, or `None` when it has none.
    pub(crate) fn new(ring: Ring, leds: usize) -> Option<Self> {
        if leds == 0 {
            return None;
        }
        let (radius, width) = ring.band();
        let outside = radius + width / 2.;
        let edge = radius - width / 2.;
        let inside = width.mul_add(-STEP_WIDTH, edge);
        let (from, to) = segment(0, leds);
        let whole = leds == 1;
        let (start, end) = (from * TAU, to.mul_add(TAU, SEAM / outside));
        let (corner, extent) = if whole {
            ((-outside, -outside), (2. * outside, 2. * outside))
        } else {
            sector_box((inside, outside), (start, end))
        };
        let corner = (corner.0 - MARGIN, corner.1 - MARGIN);
        let extent = (MARGIN.mul_add(2., extent.0), MARGIN.mul_add(2., extent.1));
        let paths = [((edge, outside), 1.), ((inside, edge), STEP_ALPHA)]
            .into_iter()
            .map(|((near, far), opacity)| {
                let shape = if whole {
                    annulus((near, far), corner)
                } else {
                    sector((near, far), (start, end), corner)
                };
                format!(
                    "<path fill=\"#fff\" fill-opacity=\"{opacity}\" fill-rule=\"evenodd\" d=\"{shape}\"/>"
                )
            })
            .collect::<Vec<_>>()
            .concat();
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {:.2} {:.2}\">{paths}</svg>",
            extent.0 * UNITS,
            extent.1 * UNITS
        );
        let turns = (0..leds)
            .map(|k| {
                let angle = real(k) * TAU / real(leds);
                (angle.cos(), angle.sin())
            })
            .collect();
        Some(Self {
            key: SharedString::from(format!("aurion/{}/{leds}", ring.word())),
            svg: svg.into_bytes(),
            corner,
            extent,
            turns,
        })
    }

    /// Returns how many LEDs the ring has.
    pub(crate) fn leds(&self) -> usize {
        self.turns.len()
    }

    /// Calls `each` with every LED of the ring of a fan `fan` across centred at `centre`, on a
    /// window of `scale` device pixels a pixel: the LED's index, the box to paint the picture
    /// in, and the turn that carries it to the LED's place.
    pub(crate) fn place(
        &self,
        (centre, fan): (Point<Pixels>, f32),
        scale: f32,
        mut each: impl FnMut(usize, Bounds<Pixels>, TransformationMatrix),
    ) {
        let bounds = Bounds::new(
            centre + point(px(self.corner.0 * fan), px(self.corner.1 * fan)),
            size(px(self.extent.0 * fan), px(self.extent.1 * fan)),
        );
        let pivot = point(
            ScaledPixels(f32::from(centre.x) * scale),
            ScaledPixels(f32::from(centre.y) * scale),
        );
        let back = point(ScaledPixels(-pivot.x.0), ScaledPixels(-pivot.y.0));
        for (k, (cos, sin)) in self.turns.iter().copied().enumerate() {
            let turn = TransformationMatrix {
                rotation_scale: [[cos, -sin], [sin, cos]],
                translation: [0., 0.],
            };
            let matrix = TransformationMatrix::unit()
                .translate(pivot)
                .compose(turn)
                .translate(back);
            each(k, bounds, matrix);
        }
    }
}

/// Returns the top-left and size of the box round the band between radii `near` and `far`
/// from angle `start` to `end`, clockwise from 12 o'clock: its four corners and every
/// quarter turn the outer arc passes.
///
/// A segment runs from at least half a turn back to at most just past half a turn on, so the
/// quarters from -1/2 to 1/2 turn are all it can pass.
fn sector_box((near, far): (f32, f32), (start, end): (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let mut low = (f32::MAX, f32::MAX);
    let mut high = (f32::MIN, f32::MIN);
    let mut take = |(x, y): (f32, f32)| {
        low = (low.0.min(x), low.1.min(y));
        high = (high.0.max(x), high.1.max(y));
    };
    for angle in [start, end] {
        take(polar(near, angle));
        take(polar(far, angle));
    }
    for quarter in [-PI, -PI / 2., 0., PI / 2., PI] {
        if start <= quarter && quarter <= end {
            take(polar(far, quarter));
        }
    }
    (low, (high.0 - low.0, high.1 - low.1))
}

/// Returns an SVG point `(x, y)` from the fan's centre, in units from the box's `corner`.
fn at((x, y): (f32, f32), corner: (f32, f32)) -> String {
    format!(
        "{:.2} {:.2}",
        (x - corner.0) * UNITS,
        (y - corner.1) * UNITS
    )
}

/// Returns the SVG path of the band between radii `near` and `far` from angle `start` to
/// `end`, clockwise from 12 o'clock, in the units of the box at `corner`.
fn sector((near, far): (f32, f32), (start, end): (f32, f32), corner: (f32, f32)) -> String {
    let large = u8::from(end - start > PI);
    let (outer_r, inner_r) = (far * UNITS, near * UNITS);
    format!(
        "M{} A{outer_r:.2} {outer_r:.2} 0 {large} 1 {} L{} A{inner_r:.2} {inner_r:.2} 0 {large} 0 {} Z",
        at(polar(far, start), corner),
        at(polar(far, end), corner),
        at(polar(near, end), corner),
        at(polar(near, start), corner),
    )
}

/// Returns the SVG path of the whole band between radii `near` and `far`, in the units of the
/// box at `corner`, filled even-odd.
fn annulus((near, far): (f32, f32), corner: (f32, f32)) -> String {
    [far, near]
        .into_iter()
        .map(|radius| {
            let r = radius * UNITS;
            format!(
                "M{} A{r:.2} {r:.2} 0 1 1 {} A{r:.2} {r:.2} 0 1 1 {} Z",
                at(polar(radius, 0.), corner),
                at(polar(radius, PI), corner),
                at(polar(radius, 0.), corner),
            )
        })
        .collect::<Vec<_>>()
        .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the turns an LED covers: centred on `k / n` as the layout puts it, so a point just
    /// before a full turn (212 of 213) belongs to LED 0 of 12, not LED 11.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn led_zero_is_centred_at_twelve() {
        assert_eq!(segment(0, 12), (-1. / 24., 1. / 24.));
        assert_eq!(segment(6, 12), (11. / 24., 13. / 24.));
        let before_a_turn = 212. / 213. - 1.;
        let (from, to) = segment(0, 12);
        assert!(from < before_a_turn && before_a_turn < to);
        let (eleven_from, _) = segment(11, 12);
        assert!(212. / 213. > eleven_from + 1. / 12.);
    }

    /// Checks a ring's drawing: one key per ring and count, one turn per LED, none for no LEDs.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_ring_has_one_picture_and_a_turn_per_led() {
        let outer = RingArt::new(Ring::Outer, 12).unwrap();
        assert_eq!(outer.key, SharedString::from("aurion/outer/12"));
        assert_eq!(outer.leds(), 12);
        let hub = RingArt::new(Ring::Hub, 8).unwrap();
        assert_eq!(hub.key, SharedString::from("aurion/hub/8"));
        assert!(RingArt::new(Ring::Hub, 0).is_none());
        let svg = String::from_utf8(outer.svg).unwrap();
        assert!(svg.starts_with("<svg"));
        assert_eq!(svg.matches("<path").count(), 2);
        assert!(svg.contains("fill-opacity=\"0.375\""));
    }

    /// Checks the turn that places an LED, clockwise about the fan's centre.
    ///
    /// The top of a 100 px fan centred at (100, 100), on the outer ring 37.5 px up, goes to 3
    /// o'clock for LED 3 of 12, to 6 o'clock for LED 6, and stays for LED 0; the centre never
    /// moves; on a 2x window every point doubles.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn each_led_is_turned_clockwise_about_the_centre() {
        let apply = |matrix: TransformationMatrix, (across, down): (f32, f32)| {
            let [[xx, xy], [yx, yy]] = matrix.rotation_scale;
            let [shift_x, shift_y] = matrix.translation;
            let (x, y) = (
                xx.mul_add(across, xy * down) + shift_x,
                yx.mul_add(across, yy * down) + shift_y,
            );
            ((x * 1000.).round() / 1000., (y * 1000.).round() / 1000.)
        };
        let outer = RingArt::new(Ring::Outer, 12).unwrap();
        let mut seen = Vec::new();
        outer.place((point(px(100.), px(100.)), 100.), 1., |k, _, matrix| {
            seen.push((k, apply(matrix, (100., 62.5)), apply(matrix, (100., 100.))));
        });
        assert_eq!(seen.len(), 12);
        assert_eq!(seen[0], (0, (100., 62.5), (100., 100.)));
        assert_eq!(seen[3], (3, (137.5, 100.), (100., 100.)));
        assert_eq!(seen[6], (6, (100., 137.5), (100., 100.)));
        let mut doubled = None;
        outer.place((point(px(100.), px(100.)), 100.), 2., |k, _, matrix| {
            if k == 3 {
                doubled = Some(apply(matrix, (200., 125.)));
            }
        });
        assert_eq!(doubled, Some((275., 200.)));
    }

    /// Checks LED 0's box on the outer ring of a 100 px fan: it holds the band's top, 40.5 px
    /// up, and its margin, and is centred across 12 o'clock.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_segment_box_holds_the_band() {
        let outer = RingArt::new(Ring::Outer, 12).unwrap();
        let mut boxes = Vec::new();
        outer.place((point(px(0.), px(0.)), 100.), 1., |_, bounds, _| {
            boxes.push(bounds);
        });
        let top = f32::from(boxes[0].origin.y);
        assert_eq!((top * 1000.).round() / 1000., -40.9);
        let left = f32::from(boxes[0].origin.x);
        let right = left + f32::from(boxes[0].size.width);
        assert!(right + left > 0. && right + left < 1.);
    }
}
