//! The titlebar, on the window's frame.
//!
//! At the left sits the app's button (its mark and name, opening the app menu); at the right
//! the page shortcuts, the inspector's toggle and the window buttons, each a 28 px icon
//! button in the third text colour, the one that is on in the text colour with no box.
//!
//! The window buttons are Windows caption areas, so the system moves, minimises, maximises and
//! closes the window, and double-clicking the drag area maximises it. The command palette and
//! the sidebar's toggle are in the app menu and on their shortcuts.

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
};

use strum::VariantArray as _;

use crate::actions::Action;
use crate::app::{Lights, Side};
use crate::icons::{MARK, icon};
use crate::kit::icon_button::strip;
use crate::kit::menu::{Anchor, Item, menu};
use crate::kit::popover::Popover;
use crate::kit::tooltip::{Show, Tip};
use crate::nav::Nav;
use crate::palette::{Base, pal};
use crate::theme::{self, Face};
use gpui_kit::component::Icon;

/// Returns the titlebar's strip, left to right in its groups: every page, then the
/// inspector's toggle.
fn top() -> [Vec<Action>; 2] {
    [
        Nav::VARIANTS.iter().map(|nav| Action::Go(*nav)).collect(),
        vec![Action::Toggle(Side::Right)],
    ]
}

/// Returns the app menu's actions while the theme shown is of `base`, in groups.
///
/// They are about and settings; the theme switch and reduced animation; the command palette
/// and the profile menu; the panel toggles; quitting, last.
fn app_menu_actions(base: Base) -> Vec<Vec<Action>> {
    vec![
        vec![Action::About, Action::Settings],
        vec![Action::theme_switch(base), Action::Motion],
        vec![Action::Palette, Action::ProfileMenu],
        Side::VARIANTS
            .iter()
            .map(|side| Action::Toggle(*side))
            .collect(),
        vec![Action::Quit],
    ]
}

/// Returns the app menu opened from `at`: [`app_menu_actions`] as rows with their icons,
/// words and shortcuts from the action table.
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
                    run: Box::new(move |this, win, app| action.run(None, this, win, app)),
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

/// Returns the app's button: its mark and name, opening the app menu; bright while the menu
/// is open, its tooltip hidden then.
fn app_button(screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    let tip = Tip::new("App menu").show(match screen.app_menu {
        Some(_) => Show::Hidden,
        None => Show::Always,
    });
    let button = Face::Strong
        .apply(div().id("app-menu"), cx)
        .flex()
        .items_center()
        .gap(theme::SPACE_8)
        .h(theme::TITLE_BUTTON)
        .px(theme::SPACE_8)
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .hover(|style| style.bg(pal(cx).elevated))
        .child(
            Icon::default()
                .path(MARK)
                .size(theme::MARK)
                .text_color(pal(cx).text),
        )
        .child("Aurion")
        .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
            let at = Anchor::of(event);
            if at.reopens(Popover::AppMenu, this.dismissed.take()) {
                this.app_menu = Some(at);
            }
            cx.notify();
        }));
    tip.when_shown(button, |button, tip| button.tooltip(tip.build()))
}

/// Returns one window button of `area`, drawn with `glyph` and named `name`.
pub(crate) fn window_button(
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
        .size(theme::WINDOW_BUTTON)
        .rounded(theme::RADIUS)
        .text_color(pal(cx).text_3)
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

/// Returns the titlebar of `screen` in `window`: the app's button, the drag area, the
/// shortcuts and the window buttons.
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
        .items_center()
        .gap(theme::GROUP_GAP)
        .w_full()
        .h(theme::TITLEBAR)
        .px(theme::FRAME)
        .child(app_button(screen, cx))
        .children(screen.app_menu.map(|at| app_menu(at, screen, cx)))
        .child(
            div()
                .id("drag")
                .window_control_area(WindowControlArea::Drag)
                .flex_1()
                .h_full(),
        )
        .child(strip("top", &top(), screen, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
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
                )),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the app menu's groups: about and settings, the theme switch and animation, the
    /// palette and profile menu, the panel toggles, quitting last.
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
                vec![Action::Palette, Action::ProfileMenu],
                vec![Action::Toggle(Side::Left), Action::Toggle(Side::Right)],
                vec![Action::Quit],
            ]
        );
    }

    /// Checks the titlebar strip: every page, then the inspector's toggle.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_top_strip_runs_pages_then_the_inspector() {
        assert_eq!(
            top(),
            [
                vec![
                    Action::Go(Nav::Devices),
                    Action::Go(Nav::Effects),
                    Action::Go(Nav::Layout)
                ],
                vec![Action::Toggle(Side::Right)],
            ]
        );
    }
}
