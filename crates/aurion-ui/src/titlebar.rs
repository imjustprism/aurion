//! The titlebar: the mark and name, the profile chooser, a sample label, the panel toggles.
//!
//! The quiet label shows while the devices are samples; the inspector's toggle shows only on
//! a page that has the inspector.
//!
//! The buttons are Windows caption areas, so the system moves, minimises, maximises and
//! closes the window, and double-clicking the drag area maximises it.

use gpui_kit::assets::IconName;
use gpui_kit::{
    App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div, px,
};

use crate::actions::Action;
use crate::app::{Lights, Shown, Side};
use crate::chooser::chooser;
use crate::colour;
use crate::icons::icon;
use crate::kit::icon_button::icon_button;
use crate::kit::tooltip::Tip;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::Inspector;

/// The brand mark's ring, its width and its corner radius: a quarter of the 12 px mark.
const MARK_RING: Pixels = px(3.);

/// Returns the toggle for the panel on `side`, bright while the panel is open.
fn toggle(screen: &Lights, side: Side, cx: &Context<'_, Lights>) -> impl IntoElement {
    let (id, shown) = match side {
        Side::Left => ("toggle-left", screen.left.shown()),
        Side::Right => ("toggle-right", screen.right.shown()),
    };
    let action = Action::Toggle(side);
    let tip = Tip::new(action.label(screen, cx).unwrap_or_default()).keys(action.shortcut());
    icon_button(
        id,
        (action.icon(), theme::ICON, tip),
        Selection::of(&shown, &Shown::Open),
        screen,
        cx,
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_dock(side, cx)))
}

/// Returns the quiet label saying the devices shown are samples, while there are any: every
/// device is a sample until the service exists.
fn sample_label(screen: &Lights, cx: &Context<'_, Lights>) -> Option<impl IntoElement> {
    (!screen.model.read(cx).devices().is_empty()).then(|| {
        Face::Small
            .apply(div().id("sample"), cx)
            .text_color(pal(cx).text_3)
            .tooltip(Tip::new("Sample devices: nothing reaches your PC's lights yet").build())
            .child("Sample devices")
    })
}

/// Returns one window button of `area`, drawn with `glyph` and named `name`.
fn window_button(
    area: WindowControlArea,
    glyph: IconName,
    name: &'static str,
    cx: &App,
) -> impl IntoElement {
    let close = matches!(area, WindowControlArea::Close);
    div()
        .id(name)
        .window_control_area(area)
        .flex()
        .items_center()
        .justify_center()
        .w(theme::WINDOW_BUTTON)
        .h_full()
        .text_color(pal(cx).text_2)
        .hover(move |style| {
            if close {
                style.bg(theme::CLOSE_HOVER).text_color(pal(cx).text)
            } else {
                style.bg(pal(cx).elevated).text_color(pal(cx).text)
            }
        })
        .tooltip(Tip::new(name).build())
        .child(icon(glyph, theme::ICON))
}

/// Returns the titlebar of `screen` in `window`: the mark and name, the profile chooser, the
/// drag area and the window buttons.
pub(crate) fn titlebar(
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let (restore, restore_name) = if window.is_maximized() {
        (IconName::Copy, "Restore")
    } else {
        (IconName::Square, "Maximise")
    };
    div()
        .flex()
        .flex_shrink_0()
        .w_full()
        .h(theme::TITLEBAR)
        .bg(pal(cx).panel)
        .child(
            div()
                .id("drag-name")
                .window_control_area(WindowControlArea::Drag)
                .flex()
                .h_full()
                .items_center()
                .gap(theme::SPACE_8)
                .pl(theme::SPACE_12)
                .pr(theme::SPACE_24)
                .child(
                    div()
                        .size(theme::MARK)
                        .rounded(MARK_RING)
                        .border(MARK_RING)
                        .border_color(colour::to_hsla(screen.accent)),
                )
                .child(Face::Strong.apply(div(), cx).child("Aurion")),
        )
        .child(chooser(screen, window, cx))
        .child(
            div()
                .id("drag")
                .window_control_area(WindowControlArea::Drag)
                .flex()
                .items_center()
                .flex_1()
                .h_full()
                .pl(theme::SPACE_12)
                .children(sample_label(screen, cx)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .pr(theme::SPACE_8)
                .child(toggle(screen, Side::Left, cx))
                .children(match screen.doc.offers(Side::Right) {
                    Inspector::Offered => Some(toggle(screen, Side::Right, cx)),
                    Inspector::Hidden => None,
                }),
        )
        .child(window_button(
            WindowControlArea::Min,
            IconName::Minus,
            "Minimise",
            cx,
        ))
        .child(window_button(
            WindowControlArea::Max,
            restore,
            restore_name,
            cx,
        ))
        .child(window_button(
            WindowControlArea::Close,
            IconName::Close,
            "Close",
            cx,
        ))
}
