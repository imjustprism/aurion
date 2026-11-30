//! The Layout page: every device drawn live at its place in the layout space, over a faint dot
//! grid, where the user drags it to where it sits.
//!
//! Each device is drawn from `aurion_core::layout`, the same geometry the whole-layout effects
//! read, so what the page shows is what the effect runs across. The model keeps every place
//! inside the space.

use aurion_core::layout::{self, Lane, Lanes, ROW_HEIGHT, ROW_WIDTH};
use aurion_core::{RoomPoint, RunAcross};
use aurion_proto::{Device, Status, Topology, Zone};
use gpui_kit::{
    AnyElement, Bounds, Context, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, Styled as _, Window, canvas, div, fill,
    point, px, size,
};

use crate::app::Lights;
use crate::colour;
use crate::kit::badge::{self, Dot, badge};
use crate::leds::{self, Shown};
use crate::live;
use crate::model::{self, Shared};
use crate::palette::pal;
use crate::theme::{self, Face};

/// The canvas's margin around the layout space.
const MARGIN: f32 = 16.;
/// The room under the layout space for the name of a device at its bottom edge.
const NAME_ROOM: f32 = 36.;
/// The spacing of the canvas's dots, from the "Canvas" mockup's 22 px grid.
const GRID: f32 = 22.;
/// The largest strip dot on the canvas.
const DOT: f32 = 6.;

/// Returns the whole layout units nearest `distance` pixels; the canvas draws one unit per
/// pixel.
pub(crate) fn units(distance: Pixels) -> i32 {
    let target = f64::from(f32::from(distance));
    let (mut low, mut high) = (-65_536_i32, 65_536_i32);
    while low < high {
        let middle = low + (high - low) / 2;
        if f64::from(middle) + 0.5 >= target {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

/// Returns `value` layout units as pixels.
fn pixels(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(i16::MAX))
}

/// Paints a 2 px dot every [`GRID`] pixels across `bounds`.
fn paint_dots(bounds: Bounds<Pixels>, window: &mut Window) {
    let dot = colour::to_hsla(theme::LED_OFF);
    let columns = leds::whole(f32::from(bounds.size.width) / GRID);
    let rows = leds::whole(f32::from(bounds.size.height) / GRID);
    for row in 1..=rows {
        for column in 1..=columns {
            let at = bounds.origin
                + point(
                    px(GRID * leds::count_f32(column)),
                    px(GRID * leds::count_f32(row)),
                );
            window.paint_quad(
                fill(Bounds::centered_at(at, size(px(2.), px(2.))), dot).corner_radii(px(1.)),
            );
        }
    }
}

/// Paints zone `zone` in lane `lane` of a box whose top-left is `origin`.
///
/// Fans are drawn as fans, a strip's LEDs where they sit, a single light as a bar, and a
/// strip whose count is not set, or a light Aurion cannot show, as an outlined bar.
fn paint_zone(
    origin: Point<Pixels>,
    (zone, lane): (&Zone, Lane),
    shown: Shown,
    window: &mut Window,
) {
    let at = |offset: RoomPoint| origin + point(px(pixels(offset.x)), px(pixels(offset.y)));
    match (zone.topology(), lane) {
        (Topology::Fans { .. }, Lane::Column(left)) => {
            let fan = pixels(layout::FAN);
            for (slot, rings) in zone.topology().fan_rings(zone.leds()).enumerate() {
                let top = (fan + pixels(layout::FAN_GAP)) * leds::count_f32(slot);
                let centre = at(RoomPoint::new(left, 0)) + point(px(fan / 2.), px(top + fan / 2.));
                leds::paint_fan(centre, fan, rings, shown, window);
            }
        }
        (Topology::Strip(_), Lane::Row(top)) if !zone.leds().is_empty() => {
            let count = leds::count_f32(zone.leds().len());
            let dot = (pixels(ROW_WIDTH) / count).min(DOT);
            for (place, led) in zone.topology().places().zip(zone.leds()) {
                let lit = match shown {
                    Shown::Lit => Some(*led),
                    Shown::Outline => None,
                };
                leds::paint_led(
                    at(layout::led_offset(Lane::Row(top), place)),
                    dot,
                    lit,
                    window,
                );
            }
        }
        (
            Topology::Fans { .. } | Topology::Strip(_) | Topology::Single,
            Lane::Row(top) | Lane::Column(top),
        ) => {
            let bar = Bounds::new(
                at(RoomPoint::new(0, top + ROW_HEIGHT / 2 - 3)),
                size(px(pixels(ROW_WIDTH)), px(6.)),
            );
            let led = match (zone.topology(), shown) {
                (Topology::Single, Shown::Lit) => zone.leds().first().copied(),
                (Topology::Fans { .. } | Topology::Strip(_) | Topology::Single, _) => None,
            };
            leds::paint_bar(led, bar, window);
        }
    }
}

/// Returns the live drawing of `device`, its box's size, reading the newest colours each frame.
fn drawing(screen: &Lights, device: &Device) -> AnyElement {
    let shown = match device.status() {
        Status::Unsupported => Shown::Outline,
        Status::Ready | Status::NeedsSetup => Shown::Lit,
    };
    let footprint = device.footprint();
    leds::painter(&screen.live, device, move |device, bounds, window| {
        let mut lanes = Lanes::new(device.zones().iter().map(Zone::topology));
        for zone in device.zones() {
            let lane = lanes.next_lane(zone.topology());
            paint_zone(bounds.origin, (zone, lane), shown, window);
        }
    })
    .w(px(pixels(footprint.width)))
    .h(px(pixels(footprint.height)))
    .into_any_element()
}

/// Returns the block of `device` at its place on the canvas: its drawing over its name, and
/// why it does not light when it does not.
fn block(screen: &Lights, device: &Device, cx: &Context<'_, Lights>) -> AnyElement {
    let id = device.id();
    let at = device.place().unwrap_or_default();
    let why =
        badge::for_status(device.status()).map(|(kind, words)| badge(kind, words, Dot::Hidden, cx));
    div()
        .id(ElementId::NamedInteger(
            "layout-device".into(),
            u64::from(id.get()),
        ))
        .absolute()
        .left(px(MARGIN + pixels(at.x)) - theme::SPACE_12)
        .top(px(MARGIN + pixels(at.y)) - theme::SPACE_12)
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .p(theme::SPACE_12)
        .rounded(theme::RADIUS_POPOVER)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .bg(pal(cx).panel)
        .cursor_grab()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.start_drag(id, event.position, cx);
                cx.stop_propagation();
            }),
        )
        .child(live::cover(&screen.live).absolute().inset_0())
        .child(drawing(screen, device))
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_6)
                .child(
                    Face::Small
                        .apply(div(), cx)
                        .child(model::friendly_name(device)),
                )
                .children(why),
        )
        .into_any_element()
}

/// Returns the canvas: the dot grid, then each device at its place, the last dragged on top.
fn board(screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    let list = screen.model.read(cx);
    let below = list
        .devices()
        .iter()
        .filter(|device| Some(device.id()) != screen.top);
    let above = list
        .devices()
        .iter()
        .filter(|device| Some(device.id()) == screen.top);
    let blocks = below.chain(above).map(|device| block(screen, device, cx));
    div()
        .id("layout-canvas")
        .relative()
        .flex_shrink_0()
        .w(px(2_f32.mul_add(MARGIN, pixels(layout::SPACE_WIDTH))))
        .h(px(
            2_f32.mul_add(MARGIN, pixels(layout::SPACE_HEIGHT)) + NAME_ROOM
        ))
        .overflow_hidden()
        .rounded(theme::RADIUS_POPOVER)
        .bg(pal(cx).stage)
        .child(
            canvas(
                |_, _, _| {},
                |bounds, (), window, _| paint_dots(bounds, window),
            )
            .absolute()
            .size_full(),
        )
        .children(blocks)
}

/// Returns the line under the canvas: what to do, and what the lights show while dragging.
fn caption(screen: &Lights, cx: &Context<'_, Lights>) -> String {
    let all = model::together(screen.model.read(cx));
    let effect = match (all.effect, all.run) {
        (Shared::Same(effect), Shared::Same(RunAcross::WholeLayout)) if effect.spatial() => {
            format!(
                " {} runs across the whole layout as placed here.",
                effect.name()
            )
        }
        (Shared::Same(effect), _) if effect.spatial() => format!(
            " {} runs along each device; choose Whole layout to run it across them.",
            effect.name()
        ),
        (Shared::Same(_) | Shared::Mixed | Shared::None, _) => String::new(),
    };
    format!("Drag each device to where it sits in your case.{effect}")
}

/// Returns the Layout tab: the canvas with the devices live, and the line under it.
pub(crate) fn doc(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .p(theme::SPACE_12)
        .child(board(screen, cx))
        .child(Face::Small.apply(div(), cx).child(caption(screen, cx)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a drag distance becomes the nearest whole units, either way.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn drags_become_whole_units() {
        assert_eq!(units(px(0.)), 0);
        assert_eq!(units(px(12.4)), 12);
        assert_eq!(units(px(12.6)), 13);
        assert_eq!(units(px(-7.6)), -8);
        assert_eq!(units(px(1e9)), 65_536);
    }
}
