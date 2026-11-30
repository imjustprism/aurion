//! The titlebar: the app menu's button, the mark and name, the profile chooser, a sample
//! label, and a group of small shortcut buttons: the command palette and the panel toggles.
//!
//! The quiet label shows while the devices are samples.
//!
//! The buttons are Windows caption areas, so the system moves, minimises, maximises and
//! closes the window, and double-clicking the drag area maximises it.

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
};

use strum::VariantArray as _;

use crate::actions::Action;
use crate::app::{Lights, Side};
use crate::chooser::chooser;
use crate::colour;
use crate::icons::{MARK, icon};
use crate::kit::icon_button::{icon_button, strip};
use crate::kit::menu::{Anchor, Item, menu};
use crate::kit::popover::Popover;
use crate::kit::tooltip::{Show, Tip};
use crate::nav::Nav;
use crate::palette::{Base, pal};
use crate::selection::Selection;
use crate::theme::{self, Face};
use gpui_kit::component::Icon;

/// Returns the titlebar's strip, left to right in its groups: every page, every panel's
/// toggle, the command palette.
fn top() -> [Vec<Action>; 3] {
    [
        Nav::VARIANTS.iter().map(|nav| Action::Go(*nav)).collect(),
        Side::VARIANTS
            .iter()
            .map(|side| Action::Toggle(*side))
            .collect(),
        vec![Action::Palette],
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

/// Returns the app menu's button, bright while its menu is open; its tooltip hides then.
fn menu_button(screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    let tip = Tip::new("Menu").show(match screen.app_menu {
        Some(_) => Show::Hidden,
        None => Show::Always,
    });
    icon_button(
        "app-menu",
        (IconName::Menu, theme::ICON, tip),
        Selection::of(&screen.app_menu.is_some(), &true),
        screen,
        cx,
    )
    .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
        let at = Anchor::of(event);
        if at.reopens(this.dismissed.take()) {
            this.app_menu = Some(at);
        }
        cx.notify();
    }))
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
        .child(div().pl(theme::SPACE_6).child(menu_button(screen, cx)))
        .children(screen.app_menu.map(|at| app_menu(at, screen, cx)))
        .child(
            div()
                .id("drag-name")
                .window_control_area(WindowControlArea::Drag)
                .flex()
                .h_full()
                .items_center()
                .gap(theme::SPACE_8)
                .pl(theme::SPACE_6)
                .pr(theme::SPACE_24)
                .child(
                    Icon::default()
                        .path(MARK)
                        .size(theme::MARK)
                        .text_color(colour::to_hsla(screen.accent)),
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
                .px(theme::SPACE_6)
                .child(strip("top", &top(), screen, cx)),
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

    /// Checks the titlebar strip: every page, then every panel's toggle, then the palette;
    /// and that no action sits in both the titlebar's strip and the sidebar's footer.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_top_strip_runs_pages_toggles_tools() {
        assert_eq!(
            top(),
            [
                vec![
                    Action::Go(Nav::Devices),
                    Action::Go(Nav::Effects),
                    Action::Go(Nav::Layout)
                ],
                vec![Action::Toggle(Side::Left), Action::Toggle(Side::Right)],
                vec![Action::Palette],
            ]
        );
        for base in [Base::Dark, Base::Light] {
            let footer: Vec<Action> = crate::left::footer_actions(base).concat();
            assert!(top().concat().iter().all(|action| !footer.contains(action)));
        }
    }
}
