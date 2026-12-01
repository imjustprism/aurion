//! The titlebar, 48 px on the window's frame.
//!
//! Nothing else is in it: the app's mark and name with a chevron (the app menu's button), the
//! sidebar's toggle, a search field centred in the window that opens the command palette, and
//! the window buttons.
//!
//! The window buttons are Windows caption areas, so the system moves, minimises, maximises and
//! closes the window, and double-clicking the drag area maximises it.

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
};

use crate::actions::Action;
use crate::app::{Lights, Shown};
use crate::icons::{MARK, icon};
use crate::kit::kbd::spaced;
use crate::kit::menu::{Anchor, Item, menu};
use crate::kit::popover::Popover;
use crate::kit::tooltip::{Show, Tip};
use crate::palette::{Base, Fill, fill, pal};
use crate::theme::{self, Face};

/// Returns the app menu's actions in their groups: About and Settings; the theme switch and
/// reduced animation; the command palette and the sidebar's toggle; quitting.
fn app_menu_actions(base: Base) -> Vec<Vec<Action>> {
    vec![
        vec![Action::About, Action::Settings],
        vec![Action::theme_switch(base), Action::Motion],
        vec![Action::Palette, Action::Sidebar],
        vec![Action::Quit],
    ]
}

/// Returns the app menu opened at `at`.
fn app_menu(at: Anchor, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let groups = app_menu_actions(pal(cx).base)
        .into_iter()
        .map(|group| {
            group
                .into_iter()
                .map(|action| Item {
                    icon: action.icon(),
                    label: action.label(screen, cx).unwrap_or_default().into(),
                    keys: action.shortcut(),
                    run: Box::new(move |this, win, app| action.run(this, win, app)),
                })
                .collect()
        })
        .collect();
    menu(
        (Popover::AppMenu, at),
        groups,
        |this| this.app_menu = None,
        screen,
        cx,
    )
}

/// Returns the app's button: its mark, "Aurion" and a chevron, on the selected fill while the
/// app menu is open, opening it under the button.
fn app_button(screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    let open = screen.app_menu.is_some();
    let tip = Tip::new("App menu").show(if open { Show::Hidden } else { Show::Always });
    let button = Face::Strong
        .apply(div().id("app-menu"), cx)
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::SPACE_8)
        .h(theme::TITLE_BUTTON)
        .px(theme::SPACE_8)
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .when(open, |button| button.bg(fill(pal(cx), Fill::Selected)))
        .hover(|style| style.bg(fill(pal(cx), Fill::Control)))
        .child(
            Icon::default()
                .path(MARK)
                .size(theme::MARK)
                .text_color(pal(cx).text),
        )
        .child("Aurion")
        .child(
            div()
                .text_color(pal(cx).text_3)
                .child(icon(IconName::ChevronDown, theme::ICON)),
        )
        .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
            if Anchor::of(event).reopens(Popover::AppMenu, this.dismissed.take()) {
                this.app_menu = Some(Anchor::home());
            }
            cx.notify();
        }));
    tip.when_shown(button, |button, tip| button.tooltip(tip.build()))
}

/// Returns the sidebar's toggle: the panel icon, open or folded as the sidebar is.
fn sidebar_button(screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    let (glyph, words) = match screen.sidebar.shown() {
        Shown::Open => (IconName::PanelLeft, "Hide the sidebar"),
        Shown::Closed => (IconName::PanelLeftOpen, "Show the sidebar"),
    };
    div()
        .id("sidebar-toggle")
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(theme::TITLE_BUTTON)
        .rounded(theme::RADIUS)
        .text_color(pal(cx).text_2)
        .cursor_pointer()
        .hover(|style| style.bg(fill(pal(cx), Fill::Control)))
        .tooltip(Tip::new(words).keys(Action::Sidebar.shortcut()).build())
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_sidebar(cx)))
        .child(icon(glyph, theme::ICON))
}

/// Returns the search field centred in the titlebar: its icon, "Search" and its key hint,
/// opening the command palette.
fn search(cx: &Context<'_, Lights>) -> impl IntoElement {
    let keys = Action::Palette.shortcut().map(spaced);
    div()
        .id("search")
        .flex()
        .items_center()
        .gap(theme::SPACE_8)
        .w(theme::SEARCH_WIDTH)
        .h(theme::FIELD)
        .px(theme::SPACE_12)
        .rounded(theme::RADIUS)
        .bg(fill(pal(cx), Fill::Control))
        .text_color(pal(cx).text_3)
        .cursor_pointer()
        .hover(|style| style.bg(fill(pal(cx), Fill::Selected)))
        .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.open_finder(win, cx)))
        .child(icon(IconName::Search, theme::ICON))
        .child(
            Face::Ui
                .apply(div(), cx)
                .flex_1()
                .text_color(pal(cx).text_3)
                .child("Search"),
        )
        .children(keys.map(|keys| Face::Key.apply(div(), cx).child(keys)))
}

/// Returns a window button of `area` showing `glyph`, named `name` in its tooltip; the close
/// button turns the Windows red under the pointer.
pub(crate) fn window_button(
    area: WindowControlArea,
    glyph: IconName,
    name: &'static str,
    cx: &App,
) -> impl IntoElement {
    let close = matches!(area, WindowControlArea::Close);
    let (width, height) = theme::WINDOW_BUTTON;
    div()
        .id(name)
        .window_control_area(area)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(width)
        .h(height)
        .rounded(theme::RADIUS)
        .text_color(pal(cx).text_2)
        .hover(move |style| {
            if close {
                style.bg(theme::CLOSE_HOVER).text_color(pal(cx).text)
            } else {
                style
                    .bg(fill(pal(cx), Fill::Control))
                    .text_color(pal(cx).text)
            }
        })
        .tooltip(Tip::new(name).build())
        .child(icon(glyph, theme::ICON))
}

/// Returns the titlebar: the app's button and the sidebar's toggle at the left, the search
/// field centred in the window, the window buttons at the right, and the drag area under them
/// all.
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
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::SPACE_4)
        .w_full()
        .h(theme::TITLEBAR)
        .px(theme::SPACE_8)
        .child(
            div()
                .id("drag")
                .window_control_area(WindowControlArea::Drag)
                .absolute()
                .inset_0(),
        )
        .child(app_button(screen, cx))
        .child(sidebar_button(screen, cx))
        .child(div().flex_1())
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
            IconName::X,
            "Close",
            cx,
        ))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(theme::TITLEBAR)
                .flex()
                .items_center()
                .justify_center()
                .child(search(cx)),
        )
        .children(screen.app_menu.map(|at| app_menu(at, screen, cx)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the app menu's groups: only real actions, the theme switch crossing to the other
    /// base, quitting last on its own.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_app_menu_lists_real_actions() {
        assert_eq!(
            app_menu_actions(Base::Dark),
            [
                vec![Action::About, Action::Settings],
                vec![Action::theme_switch(Base::Dark), Action::Motion],
                vec![Action::Palette, Action::Sidebar],
                vec![Action::Quit],
            ]
        );
    }
}
