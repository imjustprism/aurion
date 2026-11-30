//! The left dock, which opens to its lists and closes to an icon rail.
//!
//! The navigation sits at its top, a strip of small icon buttons (Settings, the theme switch)
//! at its bottom, and between them the page's list from [`crate::lists`]; the titlebar's
//! toggle and Ctrl+B fold it. Closed, it folds to an icon rail with one button per device; the
//! icons keep their places while it opens and closes, and the strip wraps into a column.

use aurion_proto::Device;
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ElementId, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, StatefulInteractiveElement as _,
    Styled as _, div, px,
};
use strum::VariantArray as _;

use crate::actions::Action;
use crate::app::{Choice, Lights, Shown, Side};
use crate::icons::icon;
use crate::kit::icon_button::action_button;
use crate::kit::ink::{icon_ink, label_ink, lit};
use crate::kit::tooltip::Tip;
use crate::lists::{self, device_dot};
use crate::model::{self, kind_icon};
use crate::nav::{Nav, Place};
use crate::palette::{Base, ThemeId, pal};
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::Row;

/// Returns the left dock's width this frame, between its rail and its full width as its fade
/// says.
pub(crate) fn width(screen: &Lights) -> Pixels {
    let open = screen.left.open(screen.clock);
    px((f32::from(screen.left.width()) - theme::RAIL)
        .mul_add(open, theme::RAIL)
        .round())
}

/// Returns a row of the dock's icon column, `key` keying its fade.
///
/// It holds `glyph` in a 32 px icon box that never moves, then the tip's text beside it,
/// clipped by the rail and fading with the dock's opening `open`, and in a tooltip on the
/// rail. The caller adds what it does.
fn rail_row(
    (key, glyph, tip): (&ElementId, IconName, Tip),
    (chosen, open): (Selection, f32),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Button {
    let (button, level) = lit(Button::new(key.clone()), key, chosen, screen, cx);
    let name = tip.text();
    Face::Ui
        .apply(button, cx)
        .accessibility_label(name.clone())
        .relative()
        .justify_start()
        .w_full()
        .h(theme::RAIL_BUTTON)
        .rounded(theme::RADIUS)
        .overflow_hidden()
        .border(theme::HAIRLINE)
        .border_color(gpui_kit::transparent_black())
        .focus_visible(|style| style.border_color(pal(cx).border_strong))
        .cursor_pointer()
        .when(screen.left.shown() == Shown::Closed, |row| {
            row.tooltip(tip.build())
        })
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(theme::RAIL_BUTTON)
                .text_color(icon_ink(level, cx))
                .child(icon(glyph, theme::NAV_ICON)),
        )
        .child(
            div()
                .whitespace_nowrap()
                .text_color(label_ink(level, cx))
                .opacity(open)
                .child(name),
        )
}

/// Returns `row` inset from the dock's edges.
fn inset(row: Button) -> Div {
    div().flex_shrink_0().px(theme::SPACE_8).child(row)
}

/// Returns the navigation row for `nav`: on the rail an icon, opened an icon and its name.
///
/// Clicking it shows its list, opening the dock from the rail for the devices and effects
/// lists, and shows the layout and settings pages.
fn nav_row(nav: Nav, open: f32, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let key = ElementId::NamedInteger("nav".into(), nav.index());
    let tip = Tip::new(nav.name()).keys(Action::Go(nav).shortcut());
    let row = rail_row(
        (&key, nav.icon(), tip),
        (Selection::of(&nav, &screen.nav()), open),
        screen,
        cx,
    );
    inset(row.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to(nav, cx))))
}

/// Where a rail button's live colour dot sits, from its top and left: the icon box's top
/// right corner, the dot's centre on the 18 px icon's edge.
const DOT_AT: (Pixels, Pixels) = (px(5.), px(22.));

/// Returns the rail's button for `device`: its type icon with its live colour as a dot at the
/// corner, named in a tooltip, selecting it when clicked.
fn rail_device(device: &Device, open: f32, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let row = Row::Device(device.id());
    let key = ElementId::NamedInteger("rail-device".into(), u64::from(device.id().get()));
    let tip = Tip::new(model::friendly_name(device));
    let button = rail_row(
        (&key, kind_icon(device.kind), tip),
        (Selection::of(&row, &screen.row), open),
        screen,
        cx,
    )
    .child(
        div()
            .absolute()
            .top(DOT_AT.0)
            .left(DOT_AT.1)
            .child(device_dot(device, theme::DOT, screen, cx)),
    );
    inset(
        button
            .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| this.select(row, win, cx))),
    )
}

/// Returns the built-in theme the theme switch moves to from a theme of `base`: Light from a
/// dark theme, Dark from a light one.
const fn flipped(base: Base) -> ThemeId {
    match base {
        Base::Dark => ThemeId::LIGHT,
        Base::Light => ThemeId::DEFAULT,
    }
}

/// Returns the footer's actions, left to right: each navigation entry pinned at the bottom,
/// then the theme switch, to the theme [`flipped`] gives from a theme of `base`.
fn footer_actions(base: Base) -> impl Iterator<Item = Action> {
    Nav::VARIANTS
        .iter()
        .filter(|nav| nav.place() == Place::Bottom)
        .map(|nav| Action::Go(*nav))
        .chain(std::iter::once(Action::Theme(Choice::Theme(flipped(base)))))
}

/// Returns the sidebar's footer: a strip of small icon buttons, [`footer_actions`], the
/// shown page's in the selected tone; on the rail it wraps into the icon column.
fn footer(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let page = Action::Go(screen.nav());
    div()
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .gap(theme::SPACE_4)
        .px(theme::SPACE_12)
        .py(theme::SPACE_8)
        .children(
            footer_actions(pal(cx).base)
                .zip(0_u64..)
                .map(|(action, index)| {
                    let key = ElementId::NamedInteger("footer".into(), index);
                    action_button(key, action, Selection::of(&action, &page), screen, cx)
                }),
        )
}

/// Returns the panel's inner edge on `side`: a 1 px gap with a wider grab area that resizes
/// the panel, unseen until the pointer is over it.
pub(crate) fn resizer(side: Side, cx: &Context<'_, Lights>) -> impl IntoElement {
    div()
        .relative()
        .flex_shrink_0()
        .w(theme::HAIRLINE)
        .h_full()
        .child(
            div()
                .id(match side {
                    Side::Left => "resize-left",
                    Side::Right => "resize-right",
                })
                .absolute()
                .top_0()
                .bottom_0()
                .left(-(theme::DIVIDER_GRAB / 2.))
                .w(theme::DIVIDER_GRAB)
                .rounded(theme::RADIUS_SMALL)
                .cursor_col_resize()
                .hover(|style| style.bg(pal(cx).border_strong))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.start_resize(side, cx);
                    }),
                ),
        )
}

/// How far open the dock is where its list and its rail buttons swap, each faded out there.
const SWAP: f32 = 0.5;

/// What the dock shows under its navigation.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Body {
    /// The page's list, this opaque.
    List(f32),
    /// One button per device, this opaque.
    Rail(f32),
}

/// Returns what the dock shows while `open` of the way open: the list past [`SWAP`], else the
/// rail buttons, each fading out toward the swap so neither comes in with a jump.
fn body_at(open: f32) -> Body {
    if open > SWAP {
        Body::List((open - SWAP) / (1. - SWAP))
    } else {
        Body::Rail((SWAP - open) / SWAP)
    }
}

/// Returns what the dock shows under its navigation, the dock `open` of the way open, as
/// [`body_at`] says.
fn body(open: f32, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    match body_at(open) {
        Body::List(faded) => {
            let list = match screen.nav() {
                Nav::Devices => lists::tree(screen, cx).into_any_element(),
                Nav::Effects => lists::effects(screen, cx).into_any_element(),
                Nav::Layout => lists::layout(screen, cx).into_any_element(),
                Nav::Settings => lists::settings(screen, cx).into_any_element(),
            };
            div().opacity(faded).child(list).into_any_element()
        }
        Body::Rail(faded) => div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .opacity(faded)
            .children(
                screen
                    .model
                    .read(cx)
                    .devices()
                    .iter()
                    .map(|device| rail_device(device, open, screen, cx)),
            )
            .into_any_element(),
    }
}

/// Returns the left dock and its edge.
///
/// The navigation sits at the top, then, after a gap, the shown list or the rail's device
/// buttons, and the footer's icon strip at the bottom. Its width fades between the rail and
/// its full width; only the full dock resizes.
pub(crate) fn dock(screen: &Lights, cx: &Context<'_, Lights>) -> [AnyElement; 2] {
    let open = screen.left.open(screen.clock);
    let top = Nav::VARIANTS
        .iter()
        .copied()
        .filter(|nav| nav.place() == Place::Top)
        .map(|nav| nav_row(nav, open, screen, cx));
    let panel = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(width(screen))
        .h_full()
        .overflow_hidden()
        .bg(pal(cx).panel)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_4)
                .py(theme::SPACE_8)
                .children(top),
        )
        .child(
            div()
                .id("left-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pt(theme::SPACE_8)
                .child(body(open, screen, cx)),
        )
        .child(footer(screen, cx));
    let edge = match screen.left.shown() {
        Shown::Open => resizer(Side::Left, cx).into_any_element(),
        Shown::Closed => div()
            .flex_shrink_0()
            .w(theme::HAIRLINE)
            .h_full()
            .into_any_element(),
    };
    [panel.into_any_element(), edge]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Themes;

    /// Checks the footer's actions: Settings, then the theme switch, to Light from a dark
    /// theme and to Dark from a light one, named as the built-ins are.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_switch_crosses_between_dark_and_light() {
        let themes = Themes::new(crate::palette::built_in());
        let name = |base| {
            themes
                .get(flipped(base))
                .map(|theme| theme.name.to_string())
        };
        assert_eq!(name(Base::Dark).as_deref(), Some("Light"));
        assert_eq!(name(Base::Light).as_deref(), Some("Dark"));
        let actions: Vec<Action> = footer_actions(Base::Dark).collect();
        assert_eq!(
            actions,
            [
                Action::Go(Nav::Settings),
                Action::Theme(Choice::Theme(ThemeId::LIGHT))
            ]
        );
    }

    /// Checks the dock's cross-fade: the list whole when open, the rail whole when closed,
    /// half of each a quarter from either end, and nothing at the swap.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_list_and_rail_cross_fade() {
        assert_eq!(body_at(1.), Body::List(1.));
        assert_eq!(body_at(0.), Body::Rail(1.));
        assert_eq!(body_at(0.75), Body::List(0.5));
        assert_eq!(body_at(0.25), Body::Rail(0.5));
        assert_eq!(body_at(0.5), Body::Rail(0.));
    }
}
