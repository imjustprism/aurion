//! The colour ring: a 144 px wheel of hues with the current colour in its middle, setting the
//! hue a press or a drag that began on it points at.

use std::f32::consts::TAU;

use aurion_core::Rgb8;
use gpui_kit::{
    Bounds, Entity, HitboxBehavior, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    PathBuilder, Pixels, Point, Styled as _, Window, canvas, fill, linear_color_stop,
    linear_gradient, point, px, size,
};

use crate::app::{Lights, Press};
use crate::colour;
use crate::selection::Selection;

/// The colour ring's diameter.
const RING: f32 = 144.;
/// The ring's thickness.
const RING_WIDTH: f32 = 14.;
/// The diameter of the disc in the ring's middle showing the current colour.
const DISC: f32 = 50.;
/// How many segments the ring is built from.
const SEGMENTS: u16 = 120;
/// How far each segment reaches into the next, in turns, so no seam shows.
const SEGMENT_OVERLAP: f32 = 0.001;

/// Returns the turns around the ring that `pointer` points at, when it is on the ring of
/// `outer` and `inner` radius around `centre`, with a few pixels of slack; red is at the top
/// and hue grows clockwise.
pub(crate) fn hue_at(
    centre: Point<Pixels>,
    outer: f32,
    inner: f32,
    pointer: Point<Pixels>,
) -> Option<f32> {
    let dx = f32::from(pointer.x - centre.x);
    let dy = f32::from(pointer.y - centre.y);
    let distance = dx.hypot(dy);
    (distance >= inner - 4. && distance <= outer + 4.).then(|| (dx.atan2(-dy) / TAU).rem_euclid(1.))
}

/// Whether a press over the ring reached the ring itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Over {
    /// The ring's own hitbox has the pointer.
    Ring,
    /// Something drawn above the ring, such as an open menu, has it.
    Above,
}

/// Returns the hue a press sets: the hue under the pointer when the press reached the ring,
/// none when something above it took the press.
const fn pressed_hue(over: Over, hue: Option<f32>) -> Option<f32> {
    match over {
        Over::Ring => hue,
        Over::Above => None,
    }
}

/// Returns the point `radius` from `centre` at `turns` around, clockwise from the top.
fn on_circle(centre: Point<Pixels>, radius: f32, turns: f32) -> Point<Pixels> {
    let angle = turns * TAU;
    centre + point(px(radius * angle.sin()), px(-radius * angle.cos()))
}

/// Paints the hue ring around `centre` as thin segments, each a two-stop gradient between the
/// hues at its ends, at `alpha`; GPUI gradients take two stops, so the colour wheel is many.
fn paint_ring(centre: Point<Pixels>, outer: f32, inner: f32, alpha: f32, window: &mut Window) {
    let step = 1. / f32::from(SEGMENTS);
    for index in 0..SEGMENTS {
        let start = f32::from(index) * step;
        let end = start + step + SEGMENT_OVERLAP;
        let mut path = PathBuilder::fill();
        path.move_to(on_circle(centre, outer, start));
        path.line_to(on_circle(centre, outer, end));
        path.line_to(on_circle(centre, inner, end));
        path.line_to(on_circle(centre, inner, start));
        path.close();
        let Ok(path) = path.build() else {
            continue;
        };
        let from = colour::to_hsla(colour::from_hue(start)).alpha(alpha);
        let to = colour::to_hsla(colour::from_hue(end)).alpha(alpha);
        let angle = (start + step / 2.).mul_add(360., 90.);
        window.paint_path(
            path,
            linear_gradient(
                angle,
                linear_color_stop(from, 0.),
                linear_color_stop(to, 1.),
            ),
        );
    }
}

/// Returns the colour ring with the current colour in its middle, setting the hue through
/// `entity`.
///
/// Clicking on the ring sets it, and so does dragging from a press that began on it. It is
/// dimmed and inert when `live` is unselected.
pub(crate) fn ring(entity: Entity<Lights>, current: Rgb8, live: Selection) -> impl IntoElement {
    let middle = colour::to_hsla(current);
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            let centre = bounds.center();
            let (outer, inner) = (RING / 2., RING / 2. - RING_WIDTH);
            let alpha = if live.is_selected() { 1. } else { 0.25 };
            paint_ring(centre, outer, inner, alpha, window);
            let disc = Bounds::centered_at(centre, size(px(DISC), px(DISC)));
            window.paint_quad(fill(disc, middle.alpha(alpha)).corner_radii(px(DISC / 2.)));
            if !live.is_selected() {
                return;
            }
            let down = entity.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let over = if phase.bubble() && hitbox.is_hovered(window) {
                    Over::Ring
                } else {
                    Over::Above
                };
                if let Some(hue) = pressed_hue(over, hue_at(centre, outer, inner, event.position)) {
                    down.update(cx, |this, cx| {
                        this.ring = Press::Held;
                        this.set_hue(hue, window, cx);
                    });
                }
            });
            let drag = entity;
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                let pressed = event.pressed_button == Some(MouseButton::Left);
                if let (true, true, Some(hue)) = (
                    phase.bubble(),
                    pressed,
                    hue_at(centre, outer, inner, event.position),
                ) {
                    drag.update(cx, |this, cx| this.drag_hue(hue, window, cx));
                }
            });
        },
    )
    .size(px(RING))
    .flex_shrink_0()
    .cursor_pointer()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks where the ring answers: red straight up, a quarter turn to the right, half a
    /// turn down; nothing in the hole or outside the ring.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_ring_maps_points_to_hues() {
        let centre = point(px(100.), px(100.));
        let at = |x: f32, y: f32| hue_at(centre, 90., 70., point(px(x), px(y)));
        let close = |got: Option<f32>, want: f32| got.is_some_and(|got| (got - want).abs() < 1e-4);
        assert!(close(at(100., 20.), 0.));
        assert!(close(at(180., 100.), 0.25));
        assert!(close(at(100., 180.), 0.5));
        assert_eq!(at(100., 100.), None);
        assert_eq!(at(100., 2.), None);
    }

    /// Checks the ring's press gate: a press on the ring sets the hue under it; one that an
    /// open menu above the ring took, at the same point, sets nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_press_above_the_ring_sets_nothing() {
        assert_eq!(pressed_hue(Over::Ring, Some(0.25)), Some(0.25));
        assert_eq!(pressed_hue(Over::Above, Some(0.25)), None);
        assert_eq!(pressed_hue(Over::Ring, None), None);
    }
}
