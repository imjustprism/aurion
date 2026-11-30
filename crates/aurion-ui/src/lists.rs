//! The left dock's lists: the devices tree with its context menu, the effects, the devices'
//! layout positions and the setting groups.

use std::time::Duration;

use aurion_core::{EffectKind, EffectParams, Lighting, Millis, Rgb8, VariantArray as _};
use aurion_proto::{Device, DeviceId, Status};
use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, ElementId, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Stateful,
    StatefulInteractiveElement as _, Styled, Window, canvas, div, point, px,
};

use crate::actions;
use crate::app::Lights;
use crate::colour;
use crate::icons::icon;
use crate::kit::empty::empty_state;
use crate::kit::menu::{Anchor, Item, menu};
use crate::kit::popover::Popover;
use crate::kit::row::{list_row, row_content, row_icon, row_name};
use crate::kit::swatch::colour_dot;
use crate::kit::tooltip::Tip;
use crate::leds;
use crate::live::{self, Board};
use crate::model::{self, Shared, kind_icon};
use crate::palette::pal;
use crate::render;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::{Doc, Row};

/// The size of an effect strip on the chrome: how many LEDs, each dot's size and the distance
/// from one dot to the next, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StripSize {
    /// The LEDs, at most [`MOST_STRIP_LEDS`].
    count: usize,
    /// Each dot's size.
    dot: f32,
    /// From one dot to the next.
    pitch: f32,
}

impl StripSize {
    /// Returns the strip's width: its last dot's far edge.
    pub(crate) fn width(self) -> f32 {
        f32::mul_add(
            self.pitch,
            leds::count_f32(self.count.saturating_sub(1)),
            self.dot,
        )
    }
}

/// The most LEDs an effect strip on the chrome shows.
const MOST_STRIP_LEDS: usize = 16;
/// The strip of an effect row in a list or a select: eight small dots.
pub(crate) const LIST_STRIP: StripSize = StripSize {
    count: 8,
    dot: 5.,
    pitch: 7.,
};
/// The strip of an effect in the Effects page's gallery: sixteen of the stage's strip dots.
pub(crate) const GALLERY_STRIP: StripSize = StripSize {
    count: MOST_STRIP_LEDS,
    dot: leds::STRIP_DOT,
    pitch: leds::STRIP_PITCH,
};
/// The moment of an effect the static strips in the list show.
const SNAPSHOT: Duration = Duration::from_millis(1200);
/// The colour the effect strips use when the selected lights share none.
pub(crate) const STRIP_COLOUR: Rgb8 = Rgb8::new(255, 122, 26);

/// Returns a device's colour dot `size` across: its live colour while it lights, the warning
/// colour when it needs setup, or grey when it is not supported.
pub(crate) fn device_dot(device: &Device, size: Pixels, screen: &Lights, cx: &App) -> AnyElement {
    match device.status() {
        Status::Ready => leds::dot(&screen.live, device, size)
            .flex_shrink_0()
            .size(size)
            .into_any_element(),
        Status::NeedsSetup => colour_dot(pal(cx).warn, size).into_any_element(),
        Status::Unsupported => colour_dot(pal(cx).text_3, size).into_any_element(),
    }
}

/// Returns where a device row's name starts in its content: after the chevron and the dot,
/// each followed by a gap, less the row's pull to the left; the All lights row and the zone
/// rows line up with it.
fn name_start() -> Pixels {
    theme::ICON + theme::SPACE_6 + theme::DOT + theme::SPACE_6 - theme::SPACE_4
}

/// Returns an LED count as a list row shows it at its right: plain, muted, tabular.
fn row_count(text: String, cx: &App) -> Div {
    Face::Small
        .apply(div(), cx)
        .flex_shrink_0()
        .text_color(pal(cx).text_3)
        .child(text)
}

/// Returns the key of zone `index` of device `device`, unique over every device and zone: the
/// id in the high 32 bits, the index in the low.
fn zone_key(device: DeviceId, index: usize) -> u64 {
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    (u64::from(device.get()) << 32) | u64::from(index)
}

/// Returns tree row `row` holding what `content` makes: selected when the tree has it,
/// selecting it when clicked, and opening the device menu on a right click.
fn tree_row(
    row: Row,
    content: impl FnOnce(f32) -> Div,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let (id, depth, device) = match row {
        Row::All => (ElementId::Name("tree-all".into()), 0, None),
        Row::Device(device) => (
            ElementId::NamedInteger("tree-device".into(), u64::from(device.get())),
            0,
            Some(device),
        ),
        Row::Zone(device, index) => (
            ElementId::NamedInteger("tree-zone".into(), zone_key(device, index)),
            1,
            None,
        ),
    };
    list_row(
        (&id, depth),
        Selection::of(&row, &screen.row),
        content,
        screen,
        cx,
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| this.select(row, win, cx)))
    .on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
            if let Some(device) = device {
                this.menu = Some((device, event.position));
                cx.notify();
            }
        }),
    )
    .into_any_element()
}

/// Returns the list row of `device`: chevron, its live or status colour as a quiet dot, its
/// name, and at the right its LED count while it can light.
fn device_row(device: &Device, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let id = device.id();
    let open = screen.expanded.contains(&id);
    let chevron = div()
        .id(ElementId::NamedInteger(
            "chevron".into(),
            u64::from(id.get()),
        ))
        .flex_shrink_0()
        .text_color(pal(cx).text_3)
        .tooltip(Tip::new(if open { "Collapse" } else { "Expand" }).build())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.toggle(id, cx);
            }),
        )
        .child(icon(
            if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            },
            theme::ICON,
        ));
    let content = |level| {
        row_content()
            .ml(-theme::SPACE_4)
            .child(chevron)
            .child(device_dot(device, theme::DOT, screen, cx))
            .child(row_name(model::friendly_name(device), level, cx))
            .children(model::lit_count(device).map(|count| row_count(count.to_string(), cx)))
    };
    tree_row(Row::Device(id), content, screen, cx)
}

/// Returns the list row of zone `index` of `device`, indented under it: its name, its header
/// label, and its LED count at the right.
fn zone_row(
    device: &Device,
    index: usize,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Option<AnyElement> {
    let zone = device.zones().get(index)?;
    let count = zone
        .topology()
        .led_count()
        .map_or_else(|| "\u{2014}".to_owned(), |count| count.to_string());
    let label = zone.label().map(|label| {
        Face::Data
            .apply(div(), cx)
            .text_color(pal(cx).text_3)
            .child(label.to_owned())
    });
    let content = |level| {
        row_content()
            .pl(name_start() - theme::INDENT + theme::SPACE_12)
            .child(row_name(zone.name().to_owned(), level, cx).flex_none())
            .children(label)
            .child(div().flex_1())
            .child(row_count(count, cx))
    };
    Some(tree_row(Row::Zone(device.id(), index), content, screen, cx))
}

/// Returns the devices list: `All lights`, then each device with its zones
/// when open.
pub(crate) fn tree(screen: &Lights, cx: &Context<'_, Lights>) -> Stateful<Div> {
    let list = screen.model.read(cx);
    let content = |level| {
        row_content()
            .pl(name_start())
            .child(row_name("All lights", level, cx))
    };
    let mut rows: Vec<AnyElement> = vec![tree_row(Row::All, content, screen, cx)];
    for device in list.devices() {
        rows.push(device_row(device, screen, cx));
        if screen.expanded.contains(&device.id()) {
            rows.extend(
                (0..device.zones().len()).filter_map(|index| zone_row(device, index, screen, cx)),
            );
        }
    }
    div()
        .id("tree")
        .track_focus(&screen.focus.tree)
        .on_key_down(
            cx.listener(|this, event: &KeyDownEvent, win, cx| this.on_tree_key(event, win, cx)),
        )
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .children(rows)
}

/// Returns the device menu while one is open: open the device, set its LED counts when it
/// has strips, and copy its USB id when it has one.
pub(crate) fn device_menu(screen: &Lights, cx: &Context<'_, Lights>) -> Option<AnyElement> {
    let (id, at) = screen.menu?;
    let device = screen.model.read(cx).get(id)?;
    let items = actions::of_device(device)
        .map(|(label, action)| Item {
            icon: action.icon(),
            label: label.into(),
            keys: None,
            run: Box::new(move |this, win, app| action.run(None, this, win, app)),
        })
        .collect();
    let anchor = (Popover::DeviceMenu(id), Anchor::Press(at));
    Some(menu(anchor, vec![items], close_menu, screen, cx))
}

/// Closes the device menu.
fn close_menu(screen: &mut Lights) {
    screen.menu = None;
}

/// Returns `effect` with its own defaults in `colour`, for previews.
pub(crate) fn preview_lighting(effect: EffectKind, colour: Rgb8) -> Lighting {
    Lighting {
        params: EffectParams {
            colour,
            ..EffectParams::for_effect(effect)
        },
        ..Lighting::of(effect)
    }
}

/// The colours an effect strip in the chrome is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StripInk {
    /// The colour the effect is shown in.
    pub(crate) colour: Rgb8,
    /// The colour of a dot whose LED is off: a neutral track from the theme, so a dark dot
    /// never reads as a broken one on a light panel.
    pub(crate) track: Rgb8,
}

/// Returns the colour a preview shows: the selected lights' one colour `shared`, or
/// [`STRIP_COLOUR`] when they share none.
pub(crate) const fn preview_colour(shared: Shared<Rgb8>) -> Rgb8 {
    match shared {
        Shared::Same(colour) => colour,
        Shared::None | Shared::Mixed => STRIP_COLOUR,
    }
}

/// Returns the colours the effect strips show: the selected lights' one colour `shared`, or
/// [`STRIP_COLOUR`] when they share none, and the theme's track for dots that are off.
pub(crate) fn strip_ink(shared: Shared<Rgb8>, cx: &App) -> StripInk {
    StripInk {
        colour: preview_colour(shared),
        track: colour::from_rgba(pal(cx).border_strong),
    }
}

/// Returns the colour a strip dot of `led` is drawn in on the chrome: `track` while the LED
/// is too dark to show, as it is otherwise.
pub(crate) fn on_chrome(led: Rgb8, track: Rgb8) -> Rgb8 {
    if leds::displayed(led) == theme::LED_OFF {
        track
    } else {
        led
    }
}

/// Fills `out` with `lighting` at time `at`, each LED too dark to show on the chrome given
/// `track`'s colour, so an off LED never reads as a broken one.
fn strip_colours((lighting, track): (&Lighting, Rgb8), at: Millis, out: &mut [Rgb8]) {
    render::preview(out, lighting, at, 0);
    for led in out.iter_mut() {
        *led = on_chrome(*led, track);
    }
}

/// Paints the dots of a `size` strip of `lighting` at time `at`, from the left middle of
/// `bounds`.
fn paint_effect_strip(
    (lighting, track): (&Lighting, Rgb8),
    (size, at): (StripSize, Millis),
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let mut room = [Rgb8::BLACK; MOST_STRIP_LEDS];
    let leds = room
        .get_mut(..size.count.min(MOST_STRIP_LEDS))
        .unwrap_or_default();
    strip_colours((lighting, track), at, leds);
    for (index, led) in leds.iter().enumerate() {
        let x = f32::mul_add(size.pitch, leds::count_f32(index), size.dot / 2.);
        leds::paint_led(
            point(bounds.origin.x + px(x), bounds.center().y),
            size.dot,
            Some(*led),
            window,
        );
    }
}

/// Returns `strip` sized for a `size` strip.
fn strip_sized<E: Styled>(strip: E, size: StripSize) -> E {
    strip.flex_shrink_0().w(px(size.width())).h(px(size.dot))
}

/// Returns a [`LIST_STRIP`] showing `effect` in `ink` at a fixed moment.
pub(crate) fn effect_strip(effect: EffectKind, ink: StripInk) -> impl IntoElement {
    let lighting = preview_lighting(effect, ink.colour);
    strip_sized(
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let at = render::millis(SNAPSHOT);
                paint_effect_strip((&lighting, ink.track), (LIST_STRIP, at), bounds, window);
            },
        ),
        LIST_STRIP,
    )
}

/// Returns a `size` strip showing `effect` in `ink` as it runs, a slot on `live`.
pub(crate) fn live_effect_strip(
    live: &Board,
    (effect, size): (EffectKind, StripSize),
    ink: StripInk,
) -> impl IntoElement {
    let lighting = preview_lighting(effect, ink.colour);
    strip_sized(
        live::preview_slot(live, lighting, move |lighting, at, bounds, window| {
            paint_effect_strip((lighting, ink.track), (size, at), bounds, window);
        }),
        size,
    )
}

/// Returns whether `effect` is the one the selected lights run, `shown`: chosen only while
/// they all run it, so no effect is marked while they differ or none is ready.
pub(crate) fn running(effect: EffectKind, shown: Shared<EffectKind>) -> Selection {
    Selection::of(&Shared::Same(effect), &shown)
}

/// Returns the trailing slot of an effect row: a check while it is `chosen`, else empty room
/// of the same width, so what comes before it lines up.
pub(crate) fn check_slot(chosen: Selection, cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .w(theme::ICON)
        .text_color(pal(cx).text)
        .children(
            chosen
                .is_selected()
                .then(|| icon(IconName::Check, theme::ICON)),
        )
}

/// Returns the effects list: one row per effect, the one the selected lights run checked,
/// opening its page.
pub(crate) fn effects(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let shown = screen.shown(cx);
    let colour = strip_ink(shown.colour, cx);
    let active = screen.doc;
    div().flex().flex_col().gap(theme::SPACE_2).children(
        EffectKind::VARIANTS
            .iter()
            .zip(0_u64..)
            .map(|(&effect, index)| {
                let doc = Doc::Effect(effect);
                let content = |level| {
                    row_content()
                        .child(row_name(effect.name(), level, cx))
                        .child(effect_strip(effect, colour))
                        .child(check_slot(running(effect, shown.effect), cx))
                };
                let id = ElementId::NamedInteger("effect-row".into(), index);
                list_row((&id, 0), Selection::of(&doc, &active), content, screen, cx).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.open_doc(doc, cx)),
                )
            }),
    )
}

/// Returns the layout list: each device with its position on the canvas, the one picked on
/// the canvas chosen; picking a row picks its device there.
pub(crate) fn layout(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let list = screen.model.read(cx);
    let none = list.devices().is_empty().then(|| {
        div()
            .px(theme::SPACE_12 + theme::SPACE_4)
            .child(empty_state("No devices to place.", None, cx))
    });
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .children(none)
        .children(list.devices().iter().map(|device| {
            let picked = device.id();
            let at = device.place().unwrap_or_default();
            let place = format!("{}, {}", at.x, at.y);
            let content = |level| {
                row_content()
                    .child(row_icon(kind_icon(device.kind), level, cx))
                    .child(row_name(model::friendly_name(device), level, cx))
                    .child(
                        Face::Small
                            .apply(div(), cx)
                            .text_color(pal(cx).text_3)
                            .child(place),
                    )
            };
            let id = ElementId::NamedInteger("layout-row".into(), u64::from(device.id().get()));
            let chosen = Selection::of(&Some(picked), &screen.top);
            list_row((&id, 0), chosen, content, screen, cx).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.top = Some(picked);
                    this.open_doc(Doc::Layout, cx);
                },
            ))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks where a device row's name starts, which the All lights and zone rows line up
    /// with: after the 16 px chevron, the 6 px dot and their gaps, less the row's pull.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn names_start_after_the_chevron_and_dot() {
        assert_eq!(name_start(), px(30.));
    }

    /// Checks the preview colour: the lights' one colour, or orange when they share none.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn previews_fall_back_to_orange() {
        let teal = Rgb8::new(0, 200, 180);
        assert_eq!(preview_colour(Shared::Same(teal)), teal);
        assert_eq!(preview_colour(Shared::Mixed), Rgb8::new(255, 122, 26));
        assert_eq!(preview_colour(Shared::None), Rgb8::new(255, 122, 26));
    }

    /// Checks strip dots on the chrome: an LED that is off takes the track, a lit one keeps
    /// its colour, and one just bright enough to show is kept.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn dark_strip_dots_take_the_track() {
        let track = Rgb8::new(212, 212, 212);
        assert_eq!(on_chrome(Rgb8::BLACK, track), track);
        assert_eq!(on_chrome(Rgb8::new(25, 3, 0), track), track);
        assert_eq!(
            on_chrome(Rgb8::new(200, 30, 90), track),
            Rgb8::new(200, 30, 90)
        );
        assert_eq!(on_chrome(Rgb8::new(26, 0, 0), track), Rgb8::new(26, 0, 0));
    }

    /// Checks the effect marked as running, through what the selection really shows.
    ///
    /// That is the hub's own, none for the board that waits for its LED counts though it keeps
    /// a lighting, and none while lights differ or none is ready.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_the_shared_effect_is_marked() {
        let list = crate::sample::devices().unwrap();
        let ids: Vec<DeviceId> = list.devices().iter().map(Device::id).collect();
        let hub = crate::lighting::shown_of(&list, model::Pick::Device(ids[0])).effect;
        assert_eq!(running(EffectKind::Rainbow, hub), Selection::Selected);
        assert_eq!(running(EffectKind::Solid, hub), Selection::Unselected);
        let board = crate::lighting::shown_of(&list, model::Pick::Device(ids[1])).effect;
        assert!(list.devices()[1].lighting().is_some());
        assert!(
            EffectKind::VARIANTS
                .iter()
                .all(|effect| running(*effect, board) == Selection::Unselected)
        );
        let wave = Shared::Same(EffectKind::Wave);
        assert_eq!(running(EffectKind::Wave, wave), Selection::Selected);
        assert_eq!(running(EffectKind::Rainbow, wave), Selection::Unselected);
        assert_eq!(
            running(EffectKind::Wave, Shared::Mixed),
            Selection::Unselected
        );
        assert_eq!(
            running(EffectKind::Solid, Shared::None),
            Selection::Unselected
        );
    }

    /// Checks the strips' sizes, written out: the list's eight dots and the gallery's sixteen.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn strips_are_as_wide_as_their_dots() {
        assert!((LIST_STRIP.width() - 54.).abs() < f32::EPSILON);
        assert!((GALLERY_STRIP.width() - 156.).abs() < f32::EPSILON);
    }

    /// Checks a strip's colours on the chrome: every LED of a black solid takes the track, and
    /// a lit one keeps its colour.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_strip_shows_dark_leds_on_the_track() {
        let track = Rgb8::new(212, 212, 212);
        let mut out = [Rgb8::new(1, 2, 3); 4];
        let dark = preview_lighting(EffectKind::Solid, Rgb8::BLACK);
        strip_colours((&dark, track), render::millis(SNAPSHOT), &mut out);
        assert_eq!(out, [track; 4]);
        let lit = preview_lighting(EffectKind::Solid, Rgb8::new(200, 30, 90));
        strip_colours((&lit, track), render::millis(SNAPSHOT), &mut out);
        assert_eq!(out, [Rgb8::new(200, 30, 90); 4]);
    }

    /// Checks that zone keys never collide: the 65th zone of device 1 and the first of device 2
    /// differ, as they did not when a device had room for 64 zones.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn zone_keys_are_unique() {
        assert_eq!(zone_key(DeviceId::new(1), 64), 4_294_967_360);
        assert_eq!(zone_key(DeviceId::new(2), 0), 8_589_934_592);
        assert_ne!(
            zone_key(DeviceId::new(1), 64),
            zone_key(DeviceId::new(2), 0)
        );
    }
}
