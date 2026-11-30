//! The titlebar: the app menu's button, the mark and name, the profile chooser, a sample
//! label, and a group of small shortcut buttons: the command palette and the panel toggles.
//!
//! The quiet label shows while the devices are samples; the inspector's toggle shows only on
//! a page that has the inspector.
//!
//! The buttons are Windows caption areas, so the system moves, minimises, maximises and
//! closes the window, and double-clicking the drag area maximises it.

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, StatefulInteractiveElement as _, Styled as _, Window,
    WindowControlArea, div, px,
};

use strum::VariantArray as _;

use crate::actions::Action;
use crate::app::{Lights, Shown, Side};
use crate::chooser::chooser;
use crate::colour;
use crate::icons::icon;
use crate::kit::icon_button::{action_button, icon_button};
use crate::kit::menu::{Anchor, Item, menu};
use crate::kit::popover::Popover;
use crate::kit::tooltip::{Show, Tip};
use crate::nav::Nav;
use crate::palette::{Base, pal};
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::{Doc, Inspector};

/// The brand mark's ring, its width and its corner radius: a quarter of the 12 px mark.
const MARK_RING: Pixels = px(3.);

/// Returns the titlebar's shortcut buttons for page `doc`, left to right.
///
/// That is the command palette, then the toggle of each panel the page has, each bright while
/// its panel is open, as `shown` says, left first.
fn shortcuts(doc: Doc, shown: [Shown; 2]) -> impl Iterator<Item = (Action, Selection)> {
    let panels = Side::VARIANTS
        .iter()
        .zip(shown)
        .filter(move |(side, _)| doc.offers(**side) == Inspector::Offered)
        .map(|(side, shown)| (Action::Toggle(*side), Selection::of(&shown, &Shown::Open)));
    std::iter::once((Action::Palette, Selection::Unselected)).chain(panels)
}

/// Returns the app menu's actions for page `doc` while the theme shown is of `base`, in
/// groups: settings; the theme switch and the command palette; the panel toggles the page
/// has; quitting.
fn app_menu_actions(doc: Doc, base: Base) -> Vec<Vec<Action>> {
    let panels = Side::VARIANTS
        .iter()
        .filter(|side| doc.offers(**side) == Inspector::Offered)
        .map(|side| Action::Toggle(*side))
        .collect();
    vec![
        vec![Action::Go(Nav::Settings)],
        vec![Action::theme_switch(base), Action::Palette],
        panels,
        vec![Action::Quit],
    ]
}

/// Returns the app menu opened from `at`: [`app_menu_actions`] as rows with their icons,
/// words and shortcuts from the action table.
fn app_menu(at: Anchor, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let groups = app_menu_actions(screen.doc, pal(cx).base)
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
        this.app_menu = Some(Anchor::of(event));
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
                .children(
                    shortcuts(screen.doc, [screen.left.shown(), screen.right.shown()])
                        .zip(0_u64..)
                        .map(|((action, state), index)| {
                            let key = ElementId::NamedInteger("top".into(), index);
                            action_button(key, action, state, screen, cx)
                        }),
                ),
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

    /// Checks the app menu's groups: settings, the theme switch and palette, the page's panel
    /// toggles, quitting; Settings has no inspector toggle.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_app_menu_lists_real_actions() {
        assert_eq!(
            app_menu_actions(Doc::Lights, Base::Dark),
            [
                vec![Action::Go(Nav::Settings)],
                vec![Action::theme_switch(Base::Dark), Action::Palette],
                vec![Action::Toggle(Side::Left), Action::Toggle(Side::Right)],
                vec![Action::Quit],
            ]
        );
        assert_eq!(
            app_menu_actions(Doc::Settings, Base::Light).get(2),
            Some(&vec![Action::Toggle(Side::Left)])
        );
    }

    /// Checks the shortcut group: the palette, then the panels the page has, each bright while
    /// its panel is open; Settings has no inspector toggle.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_shortcuts_follow_the_page_panels() {
        let lights: Vec<_> = shortcuts(Doc::Lights, [Shown::Open, Shown::Closed]).collect();
        assert_eq!(
            lights,
            [
                (Action::Palette, Selection::Unselected),
                (Action::Toggle(Side::Left), Selection::Selected),
                (Action::Toggle(Side::Right), Selection::Unselected),
            ]
        );
        let settings: Vec<_> = shortcuts(Doc::Settings, [Shown::Closed, Shown::Open]).collect();
        assert_eq!(
            settings,
            [
                (Action::Palette, Selection::Unselected),
                (Action::Toggle(Side::Left), Selection::Unselected),
            ]
        );
    }
}
