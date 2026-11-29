//! The left dock, which opens to its lists and closes to an icon rail.
//!
//! A fold button and the navigation sit at its top, Settings at its bottom, and between them
//! the shown tab's list from [`crate::lists`]. Closed, it folds to an icon rail with one
//! button per device; the icons keep their places while it opens and closes.

use aurion_proto::Device;
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ElementId, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, StatefulInteractiveElement as _,
    Styled as _, div, px,
};

use crate::app::{Lights, Nav, Shown, Side};
use crate::fade::DOCK_FADE;
use crate::icons::icon;
use crate::kit::ink::{icon_ink, label_ink, lit};
use crate::kit::section::divider;
use crate::kit::swatch::colour_dot;
use crate::kit::tooltip::Tip;
use crate::lists::{self, device_colour, kind_icon};
use crate::model;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::Row;

/// Returns the icon of a navigation tab.
const fn nav_icon(nav: Nav) -> IconName {
    match nav {
        Nav::Devices => IconName::LayoutGrid,
        Nav::Effects => IconName::Sun,
        Nav::Layout => IconName::PanelsTopLeft,
        Nav::Settings => IconName::Settings,
    }
}

/// Returns the shortcut of a navigation tab.
const fn nav_keys(nav: Nav) -> &'static str {
    match nav {
        Nav::Devices => "Ctrl+1",
        Nav::Effects => "Ctrl+2",
        Nav::Layout => "Ctrl+3",
        Nav::Settings => "Ctrl+4",
    }
}

/// Where a dock row's name shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Caption {
    /// Beside the icon while the dock is open, in a tooltip on the rail.
    Beside,
    /// Only in a tooltip, the dock open or not.
    Tooltip,
}

/// Returns the left dock's width this frame, between its rail and its full width as its fade
/// says.
pub(crate) fn width(screen: &Lights) -> Pixels {
    let open = screen.left_fade.level(screen.clock, DOCK_FADE);
    px((f32::from(screen.left.width) - theme::RAIL)
        .mul_add(open, theme::RAIL)
        .round())
}

/// Returns a row of the dock's icon column, `key` keying its fade.
///
/// It holds `glyph` in a 32 px icon box that never moves, then the tip's text where `caption`
/// says: beside the icon, clipped by the rail and fading with the dock's opening `open`, or in
/// a tooltip. The caller adds what it does.
fn rail_row(
    (key, glyph, tip, caption): (&ElementId, IconName, Tip, Caption),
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
        .when(
            caption == Caption::Tooltip || screen.left.shown == Shown::Closed,
            |row| row.tooltip(tip.build()),
        )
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
                .opacity(match caption {
                    Caption::Beside => open,
                    Caption::Tooltip => 0.,
                })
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
/// lists, and opens the layout and settings tabs.
fn nav_row(nav: Nav, open: f32, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let index = match nav {
        Nav::Devices => 0,
        Nav::Effects => 1,
        Nav::Layout => 2,
        Nav::Settings => 3,
    };
    let key = ElementId::NamedInteger("nav".into(), index);
    let tip = Tip::new(nav.name()).keys(nav_keys(nav));
    let row = rail_row(
        (&key, nav_icon(nav), tip, Caption::Beside),
        (Selection::of(&nav, &screen.nav), open),
        screen,
        cx,
    );
    inset(row.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to(nav, cx))))
}

/// Returns the button at the dock's top that opens it from the rail or closes it to the rail.
fn fold_row(open: f32, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let (glyph, name) = match screen.left.shown {
        Shown::Open => (IconName::PanelLeft, "Collapse sidebar"),
        Shown::Closed => (IconName::PanelLeftOpen, "Expand sidebar"),
    };
    let key = ElementId::Name("fold".into());
    let row = rail_row(
        (&key, glyph, Tip::new(name).keys("Ctrl+B"), Caption::Tooltip),
        (Selection::Unselected, open),
        screen,
        cx,
    );
    inset(row.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_dock(Side::Left, cx))))
}

/// Returns the rail's button for `device`: its type icon with its live colour as a dot at the
/// corner, named in a tooltip, selecting it when clicked.
fn rail_device(device: &Device, open: f32, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let row = Row::Device(device.id());
    let key = ElementId::NamedInteger("rail-device".into(), u64::from(device.id().get()));
    let tip = Tip::new(model::friendly_name(device));
    let button = rail_row(
        (&key, kind_icon(device.kind), tip, Caption::Beside),
        (Selection::of(&row, &screen.row), open),
        screen,
        cx,
    )
    .child(
        colour_dot(device_colour(device, cx), theme::DOT)
            .absolute()
            .top(px(5.))
            .left(px(22.)),
    );
    inset(
        button
            .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| this.select(row, win, cx))),
    )
}

/// Returns the divider on the dock's inner edge: a 1 px line with a wider grab area that
/// resizes the dock on `side`.
pub(crate) fn resizer(side: Side, cx: &Context<'_, Lights>) -> impl IntoElement {
    div()
        .relative()
        .flex_shrink_0()
        .w(theme::HAIRLINE)
        .h_full()
        .bg(pal(cx).border)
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
                .cursor_col_resize()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.start_resize(side, cx);
                    }),
                ),
        )
}

/// Returns what the dock shows under its navigation: opened, the shown tab's list; on the
/// rail, one button per device.
fn body(open: f32, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    match screen.left.shown {
        Shown::Open => match screen.nav {
            Nav::Devices => lists::tree(screen, cx).into_any_element(),
            Nav::Effects => lists::effects(screen, cx).into_any_element(),
            Nav::Layout => lists::layout(screen, cx).into_any_element(),
            Nav::Settings => lists::settings(screen, cx).into_any_element(),
        },
        Shown::Closed => div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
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
/// The fold button and the navigation sit at the top, then a divider, the shown list or the
/// rail's device buttons, and Settings at the bottom. Its width fades between the rail and
/// its full width; only the full dock resizes.
pub(crate) fn dock(screen: &Lights, cx: &Context<'_, Lights>) -> [AnyElement; 2] {
    let open = screen.left_fade.level(screen.clock, DOCK_FADE);
    let top = [Nav::Devices, Nav::Effects, Nav::Layout];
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
                .child(fold_row(open, screen, cx))
                .children(top.map(|nav| nav_row(nav, open, screen, cx))),
        )
        .child(div().px(theme::SPACE_8).child(divider(cx)))
        .child(
            div()
                .id("left-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pt(theme::SPACE_8)
                .child(body(open, screen, cx)),
        )
        .child(
            div()
                .py(theme::SPACE_8)
                .child(nav_row(Nav::Settings, open, screen, cx)),
        );
    let edge = match screen.left.shown {
        Shown::Open => resizer(Side::Left, cx).into_any_element(),
        Shown::Closed => div()
            .flex_shrink_0()
            .w(theme::HAIRLINE)
            .h_full()
            .bg(pal(cx).border)
            .into_any_element(),
    };
    [panel.into_any_element(), edge]
}
