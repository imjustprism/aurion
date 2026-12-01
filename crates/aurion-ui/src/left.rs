//! The sidebar, on the window's frame with no panel and no edge.
//!
//! All lights, each device with its units indented under it and a small live colour dot at
//! the right, then Effects and Profiles, and Settings at the foot. A selected row is a soft
//! fill; nothing is boxed. The titlebar's toggle and Ctrl+B fold it away; it fades between
//! none and its width.

use aurion_proto::{Device, DeviceId, Status};
use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Rgba, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, div, px,
};

use crate::app::Lights;
use crate::icons::icon;
use crate::kit::ink::{Ground, IconState, icon_colour, icon_ink_on};
use crate::kit::row::{Response, list_row, row_content};
use crate::kit::swatch::colour_dot;
use crate::leds;
use crate::model::{self, kind_icon};
use crate::nav::{Nav, Place};
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::{Doc, Row, rows};
use strum::VariantArray as _;

/// The share of the attention colour in the halo round a needs-you dot, as the design draws
/// it.
const HALO: f32 = 0.22;
/// The halo's width round a needs-you dot, on each side.
const HALO_WIDTH: Pixels = px(3.);
/// The widest the active profile's name is at the right of the Profiles row.
const PROFILE_NAME: Pixels = px(96.);

/// Returns the sidebar's width this frame: none folded away, its full width open, and between
/// them as its fade says.
pub(crate) fn width(screen: &Lights) -> Pixels {
    px((theme::SIDEBAR * screen.sidebar.open(screen.clock)).round())
}

/// Returns a sidebar row keyed `key` with `glyph` (or the room of one) and `words` in `ink`,
/// then `tail`, selected as `chosen` says; the caller adds what it does.
fn row(
    (key, glyph, words): (ElementId, Option<IconName>, SharedString),
    (ink, rest, tail): (Rgba, IconState, Option<AnyElement>),
    chosen: Selection,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    let glass = Ground::Glass(screen.frame_alpha());
    let response = response(glyph, rest);
    let content = |level: f32| {
        let glyph_ink = match rest {
            IconState::Disabled => icon_colour(pal(cx), glass, IconState::Disabled),
            IconState::Rest | IconState::Hover | IconState::Selected => {
                icon_ink_on(level, glass, cx)
            }
        };
        let lead = div().flex_shrink_0().w(theme::ICON).text_color(glyph_ink);
        let lead = match glyph {
            Some(glyph) => lead.child(icon(glyph, theme::ICON)),
            None => lead,
        };
        row_content()
            .gap(theme::SPACE_12)
            .child(lead)
            .child(
                Face::Ui
                    .apply(div(), cx)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(ink)
                    .child(words),
            )
            .children(tail)
    };
    list_row((&key, 0, response), chosen, content, screen, cx)
}

/// Returns whether a sidebar row with `glyph`, at rest as `rest` says, fades while hovered:
/// only its glyph brightens, so a row with none, or one Aurion cannot act on, stays still.
const fn response(glyph: Option<IconName>, rest: IconState) -> Response {
    match (glyph, rest) {
        (Some(_), IconState::Rest | IconState::Hover | IconState::Selected) => Response::Fade,
        (None, _) | (Some(_), IconState::Disabled) => Response::Still,
    }
}

/// Returns the halo and dot that say a device needs the user, in the attention colour.
fn needs_you(cx: &App) -> AnyElement {
    let attention = pal(cx).attention;
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(theme::DOT + HALO_WIDTH * 2.)
        .rounded_full()
        .bg(Rgba {
            a: HALO,
            ..attention
        })
        .child(colour_dot(attention, theme::DOT))
        .into_any_element()
}

/// Returns what sits at the right of `device`'s row, if anything.
///
/// That is its live colour while it lights, the needs-you dot while it waits for its counts,
/// the unplugged mark while it is not driven, and nothing when Aurion cannot drive it.
fn device_tail(device: &Device, screen: &Lights, cx: &App) -> Option<AnyElement> {
    let glass = Ground::Glass(screen.frame_alpha());
    match device.status() {
        Status::Ready => Some(
            leds::dot(&screen.live, device, theme::DOT)
                .flex_shrink_0()
                .size(theme::DOT)
                .into_any_element(),
        ),
        Status::NeedsSetup => Some(needs_you(cx)),
        Status::Faulted(_) => Some(
            div()
                .flex_shrink_0()
                .text_color(icon_colour(pal(cx), glass, IconState::Rest))
                .child(icon(IconName::Unplug, theme::ICON))
                .into_any_element(),
        ),
        Status::Unsupported => None,
    }
}

/// Returns the live colour of unit `index` of `device` as a dot: its first LED, the one colour
/// the hardware shows for it.
pub(crate) fn unit_dot(device: &Device, index: usize, screen: &Lights) -> AnyElement {
    let across = f32::from(theme::DOT);
    leds::painter(&screen.live, device, move |device, bounds, window, _| {
        let led = leds::unit_colour(device, index);
        leds::paint_led(bounds.center(), across, Some(led), window);
    })
    .flex_shrink_0()
    .size(theme::DOT)
    .into_any_element()
}

/// Returns the key of unit `index` of `device`, unique over every device and unit: the id in
/// the high 32 bits, the index in the low.
fn unit_key(device: DeviceId, index: usize) -> u64 {
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    (u64::from(device.get()) << 32) | u64::from(index)
}

/// Returns whether `row` is what the card shows: the lights page with that row selected.
fn on(row: Row, screen: &Lights) -> Selection {
    Selection::of(&(Doc::Lights, row), &(screen.doc, screen.row))
}

/// Returns `line` selecting `row` when clicked.
fn selecting(line: Stateful<Div>, row: Row, cx: &Context<'_, Lights>) -> AnyElement {
    line.on_click(cx.listener(move |this, _: &ClickEvent, win, cx| this.select(row, win, cx)))
        .into_any_element()
}

/// Returns `device`'s row: a click selects it, a right click opens its menu.
fn device_row(device: &Device, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let id = device.id();
    let (ink, rest) = match device.status() {
        Status::Ready | Status::NeedsSetup => (pal(cx).text, IconState::Rest),
        Status::Unsupported | Status::Faulted(_) => (pal(cx).text_3, IconState::Disabled),
    };
    let key = ElementId::NamedInteger("side-device".into(), u64::from(id.get()));
    let head = row(
        (
            key,
            Some(kind_icon(device.kind)),
            model::friendly_name(device).into(),
        ),
        (ink, rest, device_tail(device, screen, cx)),
        on(Row::Device(id), screen),
        screen,
        cx,
    )
    .on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
            this.menu = Some((id, event.position));
            cx.notify();
        }),
    );
    selecting(head, Row::Device(id), cx)
}

/// Returns the row of unit `index` of `device`, indented under it with its live dot.
fn unit_row(
    device: &Device,
    index: usize,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Option<AnyElement> {
    let zone = device.zones().get(index)?;
    let id = device.id();
    let unit_id = ElementId::NamedInteger("side-unit".into(), unit_key(id, index));
    let unit = Row::Zone(id, index);
    let line = row(
        (unit_id, None, zone.name().to_owned().into()),
        (
            pal(cx).text_2,
            IconState::Rest,
            Some(unit_dot(device, index, screen)),
        ),
        on(unit, screen),
        screen,
        cx,
    );
    Some(selecting(line, unit, cx))
}

/// Returns the row of All lights, which is always there, devices or none: it leads to the
/// empty card's Look again and Start the service.
fn all_row(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let all = row(
        (
            ElementId::Name("side-all".into()),
            Some(Nav::Lights.icon()),
            Nav::Lights.name().into(),
        ),
        (pal(cx).text, IconState::Rest, None),
        on(Row::All, screen),
        screen,
        cx,
    );
    selecting(all, Row::All, cx)
}

/// Returns the lights: every row [`rows`] lists, All lights first, as one keyboard stop whose
/// arrows move the selection.
fn lights(screen: &Lights, cx: &Context<'_, Lights>) -> Stateful<Div> {
    let list = screen.model.read(cx);
    let drawn = rows(list, &screen.expanded)
        .into_iter()
        .filter_map(|each| match each {
            Row::All => Some(all_row(screen, cx)),
            Row::Device(id) => list.get(id).map(|device| device_row(device, screen, cx)),
            Row::Zone(id, index) => list
                .get(id)
                .and_then(|device| unit_row(device, index, screen, cx)),
        })
        .collect::<Vec<_>>();
    div()
        .id("side-lights")
        .track_focus(&screen.focus.tree)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, win, cx| {
            this.on_tree_key(event, win, cx);
        }))
        .flex()
        .flex_col()
        .pb(theme::SPACE_24)
        .children(drawn)
}

/// Returns the row of navigation entry `nav`, opening its page; the Profiles row names the
/// active profile at its right.
fn nav_row(nav: Nav, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let tail = match nav {
        Nav::Profiles => active_profile(screen, cx),
        Nav::Lights | Nav::Effects | Nav::Layout => None,
    };
    let key = ElementId::Name(format!("side-{}", nav.name()).into());
    let chosen = Selection::of(&nav, &screen.nav());
    row(
        (key, Some(nav.icon()), nav.name().into()),
        (pal(cx).text, IconState::Rest, tail),
        chosen,
        screen,
        cx,
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to(nav, cx)))
    .into_any_element()
}

/// Returns the active profile's name, quiet at the right of the Profiles row.
fn active_profile(screen: &Lights, cx: &App) -> Option<AnyElement> {
    let profile = screen.shelf.active.and_then(|id| screen.shelf.get(id))?;
    Some(
        Face::Small
            .apply(div(), cx)
            .flex_shrink_0()
            .max_w(PROFILE_NAME)
            .truncate()
            .text_color(pal(cx).text_3)
            .child(profile.name.clone())
            .into_any_element(),
    )
}

/// Returns the sidebar while it shows any of its width: the lights, Effects and Profiles at
/// the top and Settings at the foot, at its full width inside a clip that fades with it.
pub(crate) fn sidebar(screen: &Lights, cx: &Context<'_, Lights>) -> Option<AnyElement> {
    let room = width(screen);
    if room <= px(0.) {
        return None;
    }
    let settings = row(
        (
            ElementId::Name("side-settings".into()),
            Some(IconName::Settings),
            "Settings".into(),
        ),
        (pal(cx).text, IconState::Rest, None),
        Selection::Unselected,
        screen,
        cx,
    )
    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_settings(cx)));
    let panel = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(px(theme::SIDEBAR))
        .h_full()
        .pb(theme::SPACE_8)
        .opacity(screen.sidebar.open(screen.clock))
        .child(
            div()
                .id("side-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(lights(screen, cx))
                .children(Nav::VARIANTS.iter().filter_map(|nav| match nav.place() {
                    Place::Row => Some(nav_row(*nav, screen, cx)),
                    Place::Lights | Place::Keys => None,
                })),
        )
        .child(settings);
    Some(
        div()
            .flex_shrink_0()
            .w(room)
            .h_full()
            .overflow_hidden()
            .child(panel)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the sidebar's lights start with All lights, with no devices too, so the
    /// empty card's Look again and Start the service stay one click away.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn all_lights_is_there_with_no_devices() {
        let none = aurion_proto::DeviceList::default();
        assert_eq!(rows(&none, &std::collections::HashSet::new()), [Row::All]);
    }

    /// Checks which sidebar rows fade while hovered: one whose glyph brightens, never one
    /// with no glyph or one Aurion cannot act on, where a fade would change nothing seen.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_rows_that_change_fade() {
        let glyph = Some(IconName::Settings);
        assert_eq!(response(glyph, IconState::Rest), Response::Fade);
        assert_eq!(response(glyph, IconState::Disabled), Response::Still);
        assert_eq!(response(None, IconState::Rest), Response::Still);
    }

    /// Checks the units' keys: unique over devices and units, the device in the high bits.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn unit_keys_are_unique() {
        let one = DeviceId::new(1);
        let two = DeviceId::new(2);
        assert_ne!(unit_key(one, 0), unit_key(two, 0));
        assert_ne!(unit_key(one, 0), unit_key(one, 1));
        assert_eq!(unit_key(two, 3), (2 << 32) | 3);
    }
}
