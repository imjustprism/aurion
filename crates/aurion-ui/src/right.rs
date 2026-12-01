//! The right "Lighting" dock: the effect, colour and brightness controls for the tree's
//! selection, and its facts on the Details tab. It always follows the tree's selection.

use std::f32::consts::TAU;

use aurion_core::Rgb8;
use aurion_core::{EffectKind, EffectParams, ParamId, VariantArray as _};
use aurion_proto::{DeviceList, NotReady, Status};
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, Context, Div, Entity, HitboxBehavior, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _,
    PathBuilder, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    canvas, div, fill, linear_color_stop, linear_gradient, point, px, size,
};

use crate::app::{ApplyTo, Lights, Press, RightTab, Side};
use crate::colour;
use crate::kit::badge::{self, badge};
use crate::kit::button::{Height, Variant, button};
use crate::kit::empty::empty_state;
use crate::kit::input::{Entry, Script, text_input};
use crate::kit::section::{key_code, key_value};
use crate::kit::segmented::{choices, segmented};
use crate::kit::select::{MIXED, Wiring, labelled, select, wired};
use crate::kit::slider::slider;
use crate::kit::swatch::swatch;
use crate::left::resizer;
use crate::lists::{LIST_STRIP, effect_strip, live_effect_strip, strip_ink};
use crate::model::{self, Pick, Readiness, Shared};
use crate::palette::pal;
use crate::params;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// The width of the Lighting and Details switch, as K6 draws it.
const SWITCH_WIDTH: f32 = 168.;
/// The colour ring's diameter.
const RING: f32 = 128.;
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
fn ring(entity: Entity<Lights>, current: Rgb8, live: Selection) -> impl IntoElement {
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

/// Returns the effect chooser: a select whose trigger shows the chosen effect with its strip
/// running live, and whose menu shows each effect with its strip; "Mixed" while the devices
/// differ.
pub(crate) fn effects(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let chosen = match screen.shown(cx).effect {
        Shared::Same(effect) => Some(effect),
        Shared::None | Shared::Mixed => None,
    };
    let options = EffectKind::VARIANTS
        .iter()
        .map(|effect| (SharedString::from(effect.name()), *effect))
        .collect();
    let wiring = Wiring {
        state: |this| &mut this.selects.effect,
        pick: Lights::apply_effect,
        trails: Some((
            |effect, lights, app| {
                effect_strip(effect, strip_ink(lights.shown(app).colour, app)).into_any_element()
            },
            |effect, lights, app| {
                live_effect_strip(
                    &lights.live,
                    (effect, LIST_STRIP),
                    strip_ink(lights.shown(app).colour, app),
                )
                .into_any_element()
            },
        )),
        none: MIXED,
    };
    select(
        "effect",
        (options, chosen),
        (&screen.selects.effect, wiring),
        screen,
        cx,
    )
}

/// Returns the colour section's content for `effect` with `params`: the ring, the presets and
/// the hex input for its main colour, then the swatch row of its second colour when it has one.
fn colours(
    (screen, effect, params): (&Lights, EffectKind, &EffectParams),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Div {
    let current = params.colour;
    let body = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme::SPACE_8)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, win, cx| {
            this.on_swatch_key(event, win, cx);
        }))
        .child(ring(cx.entity(), current, Selection::Selected));
    let swatches = theme::led_presets()
        .into_iter()
        .zip(&screen.focus.swatches)
        .map(|((name, colour), focus)| {
            let chosen = Selection::of(&current, &colour);
            swatch((name.into(), name, colour), focus, chosen, cx).on_click(cx.listener(
                move |this, _: &ClickEvent, win, cx| {
                    this.apply_colour(colour, win, cx);
                },
            ))
        });
    let error = (screen.hex_entry == Entry::Refused).then(|| {
        Face::Small
            .apply(div(), cx)
            .text_color(pal(cx).red)
            .child("Six hex digits, such as #FF7A1A.")
    });
    let others: Vec<Div> = effect
        .params()
        .iter()
        .filter(|spec| spec.id() != ParamId::Colour)
        .filter_map(|spec| params::colour_row((screen, spec, params), cx))
        .map(gpui_kit::Styled::w_full)
        .collect();
    body.child(
        div()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap(theme::SPACE_2)
            .children(swatches),
    )
    .child(
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_8)
            .child(Face::Small.apply(div(), cx).child("Hex"))
            .child(text_input(
                (&screen.hex, screen.hex_entry, Script::Hex),
                theme::HEX_INPUT_WIDTH,
                window,
                cx,
            )),
    )
    .children(error)
    .children(others)
}

/// Returns a percentage as the inspector writes it, a space before the unit.
fn percent_words(percent: u8) -> String {
    format!("{percent} %")
}

/// Returns the brightness value shown at the end of its row.
fn brightness_value(screen: &Lights, cx: &Context<'_, Lights>) -> SharedString {
    match screen.shown(cx).brightness {
        Shared::Same(level) => percent_words(level.percent()).into(),
        Shared::Mixed => "Mixed".into(),
        Shared::None => "\u{2014}".into(),
    }
}

/// Returns the line that says why the device `pick` names takes no lighting.
fn not_driven(list: &DeviceList, pick: Pick) -> String {
    let device = match pick {
        Pick::Device(id) => list.get(id),
        Pick::All => None,
    };
    device.and_then(model::not_driven).map_or_else(
        || "Aurion can't set its lights yet.".to_owned(),
        |why| format!("{why}."),
    )
}

/// Returns the Lighting tab for the selected row, or one line when it cannot be set here.
fn lighting(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> Div {
    let list = screen.model.read(cx);
    let (status, line) = match model::readiness(list, screen.pick()) {
        Readiness::Ready => (None, None),
        Readiness::NotReady(why) => (
            Some(Status::from(why)),
            Some(match why {
                NotReady::NeedsSetup => "Enter its LED counts on the stage first.".to_owned(),
                NotReady::Unsupported | NotReady::Faulted(_) => not_driven(list, screen.pick()),
            }),
        ),
        Readiness::NothingReady => (None, Some("No device is ready to light.".to_owned())),
    };
    if let Some(line) = line {
        let why = status
            .and_then(badge::for_status)
            .map(|(kind, words)| badge(kind, words, cx));
        return div()
            .flex()
            .flex_col()
            .items_start()
            .gap(theme::SPACE_8)
            .children(why)
            .child(empty_state(line, None, cx));
    }
    let slider = div()
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, win, cx| {
            this.on_brightness_key(event, win, cx);
        }))
        .child(slider(
            (&screen.brightness, &screen.focus.brightness),
            "Brightness",
            screen.accent,
            window,
            cx,
        ));
    let brightness = params::slider_row("Brightness", slider, brightness_value(screen, cx), cx);
    let shown = screen.shown(cx);
    let chosen = match (shown.effect, shown.params) {
        (Shared::Same(effect), Shared::Same(params)) => Some((effect, params)),
        (Shared::None | Shared::Mixed | Shared::Same(_), _) => None,
    };
    let colour = chosen
        .filter(|(effect, _)| effect.uses(ParamId::Colour))
        .map(|(effect, params)| colours((screen, effect, &params), window, cx));
    let options =
        chosen.and_then(|(effect, params)| params::options((screen, effect, &params), window, cx));
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_12 + theme::SPACE_2)
        .child(effects(screen, cx))
        .children(colour)
        .children(options)
        .child(brightness)
        .children(apply_to(screen, cx))
}

/// Returns the "Apply to" section while a device is selected.
fn apply_to(screen: &Lights, cx: &Context<'_, Lights>) -> Option<Div> {
    matches!(screen.pick(), Pick::Device(_)).then(|| {
        let wiring = wired(|this| &mut this.selects.apply, Lights::set_apply_to);
        let select = labelled(
            "apply-to",
            (choices(ApplyTo::name), Some(screen.apply_to)),
            (&screen.selects.apply, wiring),
            screen,
            cx,
        );
        params::row("Apply to", select, cx)
    })
}

/// Returns the Details tab: the facts the service reports about the selected row.
fn details(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let list = screen.model.read(cx);
    let device = match screen.pick() {
        Pick::All => None,
        Pick::Device(id) => list.get(id),
    };
    let recount = device
        .filter(|device| device.ready_lighting().is_some() && model::has_strips(device))
        .map(|device| {
            let id = device.id();
            button(
                "change-counts",
                "Set LED counts",
                (Variant::Secondary, Height::Compact),
                None,
                cx,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
                this.open_setup(id, win, cx);
            }))
        });
    let rows: Vec<Div> = match device {
        None => vec![
            key_value("Devices", list.devices().len().to_string(), cx),
            key_value("LEDs", model::lit_leds(list).to_string(), cx),
        ],
        Some(device) => {
            let leds = device
                .led_count()
                .map_or_else(|| "Not set".to_owned(), |count| count.to_string());
            let mut rows = Vec::new();
            rows.push(key_value("Maker", device.vendor.clone(), cx));
            rows.push(key_value("Model", device.name.clone(), cx));
            if let Some(hardware) = device.hardware.as_ref() {
                rows.push(key_value("Controller", hardware.controller.clone(), cx));
                rows.push(key_code("USB id", model::usb_id(hardware), cx));
            }
            rows.push(key_value("Zones", device.zones().len().to_string(), cx));
            rows.push(key_value("LEDs", leds, cx));
            rows
        }
    };
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::SPACE_8)
        .child(div().w_full().children(rows))
        .children(recount)
}

/// Returns the dock's head: "All lights" while nothing is selected, then the Lighting and
/// Details switch.
fn header(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let all = matches!(screen.pick(), Pick::All)
        .then(|| Face::Strong.apply(div(), cx).child("All lights"));
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_start()
        .gap(theme::SPACE_8)
        .children(all)
        .child(div().w(px(SWITCH_WIDTH)).child(segmented(
            "right-tab",
            &choices(RightTab::name),
            screen.right_tab,
            |this, tab, _, cx| this.show_right_tab(tab, cx),
            (screen, cx),
        )))
}

/// Returns the room the right dock takes this frame, its edge included.
///
/// That is none while hidden, its full width while open, and between them as its fade says,
/// so the centre never jumps.
pub(crate) fn room(screen: &Lights) -> Pixels {
    let open = screen.right.open(screen.clock);
    (screen.right.width() + theme::HAIRLINE) * open
}

/// Returns the right dock, or `None` while it is hidden.
///
/// It opens and closes over its fade: a clip that grows or shrinks to [`room`] over the dock
/// at its full width, so its controls slide in and out whole rather than squeeze.
pub(crate) fn dock(
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Option<[AnyElement; 2]> {
    let room = room(screen);
    if room <= px(0.) {
        return None;
    }
    let body = match screen.right_tab {
        RightTab::Lighting => lighting(screen, window, cx),
        RightTab::Details => details(screen, cx),
    };
    let panel = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(screen.right.width())
        .h_full()
        .gap(theme::SPACE_12 + theme::SPACE_2)
        .px(theme::GUTTER)
        .pt(theme::SPACE_12 + theme::SPACE_2)
        .child(header(screen, cx))
        .child(
            div()
                .id("right-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        );
    let clip = div()
        .flex()
        .flex_shrink_0()
        .w((room - theme::HAIRLINE).max(px(0.)).round())
        .h_full()
        .overflow_hidden()
        .child(panel);
    Some([
        resizer(Side::Right, cx).into_any_element(),
        clip.into_any_element(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks a percentage as the inspector writes it: a space before the unit.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn percentages_keep_a_space_before_the_unit() {
        assert_eq!(percent_words(100), "100 %");
        assert_eq!(percent_words(7), "7 %");
    }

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
