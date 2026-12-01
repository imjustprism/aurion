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
use crate::kit::ink::{Ground, IconState, icon_colour};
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
    let glass = Ground::Glass(screen.frame_alpha());
    let open = screen.app_menu.is_some();
    let tip = Tip::new("App menu").show(if open { Show::Hidden } else { Show::Always });
    let chevron = if open {
        IconState::Selected
    } else {
        IconState::Rest
    };
    let button = Face::Strong
        .apply(div().id("app-menu"), cx)
        .group("app-menu")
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
                .text_color(icon_colour(pal(cx), glass, chevron))
                .group_hover("app-menu", |style| {
                    style.text_color(icon_colour(pal(cx), glass, IconState::Hover))
                })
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
    let glass = Ground::Glass(screen.frame_alpha());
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
        .text_color(icon_colour(pal(cx), glass, IconState::Rest))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(fill(pal(cx), Fill::Control))
                .text_color(icon_colour(pal(cx), glass, IconState::Hover))
        })
        .tooltip(Tip::new(words).keys(Action::Sidebar.shortcut()).build())
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_sidebar(cx)))
        .child(icon(glyph, theme::ICON))
}

/// Returns the search field centred in the titlebar: its icon, "Search" and its key hint,
/// opening the command palette.
fn search(glass: Ground, cx: &Context<'_, Lights>) -> impl IntoElement {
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
        .text_color(icon_colour(pal(cx), glass, IconState::Rest))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(fill(pal(cx), Fill::Selected))
                .text_color(icon_colour(pal(cx), glass, IconState::Hover))
        })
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

/// A window button: what it does and the glyph Windows draws for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Caption {
    /// Minimise.
    Minimise,
    /// Maximise, while the window is not.
    Maximise,
    /// Restore, while the window is maximised.
    Restore,
    /// Close.
    Close,
}

impl Caption {
    /// Returns the button's hit-test area, its glyph in the caption font and its name.
    const fn facts(self) -> (WindowControlArea, &'static str, &'static str) {
        match self {
            Self::Minimise => (WindowControlArea::Min, "\u{E921}", "Minimise"),
            Self::Maximise => (WindowControlArea::Max, "\u{E922}", "Maximise"),
            Self::Restore => (WindowControlArea::Max, "\u{E923}", "Restore"),
            Self::Close => (WindowControlArea::Close, "\u{E8BB}", "Close"),
        }
    }
}

/// Returns window button `caption` as Windows 11 draws its own.
///
/// It is 46 px wide and the titlebar's height, flush to the window's corner, its 10 px glyph
/// from the system's caption font in the icon grey, the text colour on a soft fill under the
/// pointer, and red with a white glyph for close.
pub(crate) fn window_button(caption: Caption, glass: Ground, cx: &App) -> impl IntoElement {
    let (area, glyph, name) = caption.facts();
    let close = caption == Caption::Close;
    div()
        .id(name)
        .window_control_area(area)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(theme::WINDOW_BUTTON)
        .h_full()
        .font_family(theme::caption_font(cx))
        .text_size(theme::CAPTION_GLYPH)
        .text_color(icon_colour(pal(cx), glass, IconState::Rest))
        .hover(move |style| {
            if close {
                style.bg(theme::CLOSE_HOVER).text_color(gpui_kit::white())
            } else {
                style
                    .bg(fill(pal(cx), Fill::Control))
                    .text_color(icon_colour(pal(cx), glass, IconState::Hover))
            }
        })
        .tooltip(Tip::new(name).build())
        .child(glyph)
}

/// Returns the titlebar: the app's button and the sidebar's toggle at the left, the search
/// field centred in the window, the window buttons at the right, and the drag area under them
/// all.
pub(crate) fn titlebar(
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let glass = Ground::Glass(screen.frame_alpha());
    let size = if window.is_maximized() {
        Caption::Restore
    } else {
        Caption::Maximise
    };
    div()
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::SPACE_4)
        .w_full()
        .h(theme::TITLEBAR)
        .pl(theme::SPACE_8)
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
        .child(window_button(Caption::Minimise, glass, cx))
        .child(window_button(size, glass, cx))
        .child(window_button(Caption::Close, glass, cx))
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
                .child(search(glass, cx)),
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
