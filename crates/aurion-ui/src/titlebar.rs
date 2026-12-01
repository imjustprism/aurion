//! The titlebar, 48 px on the window's frame.
//!
//! Nothing else is in it: the app's mark and name with a chevron (the app menu's button), the
//! sidebar's toggle, a search field centred in the window that opens the command palette, and
//! the window buttons.
//!
//! The parts sit side by side in [`PARTS`] order, so the drag area never lies under a button:
//! gpui answers Windows' hit test with the first caption area in paint order that holds the
//! pointer, so a drag area under the buttons would turn every press into a window move. The
//! window buttons are Windows caption areas, so the system minimises, maximises (offering its
//! snap layouts) and closes the window; double-clicking the drag area maximises it. The search
//! field lies over the drag area and blocks the pointer from it, so a press there opens the
//! palette instead of moving the window.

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
        .occlude()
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

/// How a window button shows the pointer over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hover {
    /// The soft control fill, the glyph in the text colour.
    Fill,
    /// The Windows close red, the glyph white.
    Red,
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
    let close = match caption {
        Caption::Close => Hover::Red,
        Caption::Minimise | Caption::Maximise | Caption::Restore => Hover::Fill,
    };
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
        .hover(move |style| match close {
            Hover::Red => style.bg(theme::CLOSE_HOVER).text_color(gpui_kit::white()),
            Hover::Fill => style
                .bg(fill(pal(cx), Fill::Control))
                .text_color(icon_colour(pal(cx), glass, IconState::Hover)),
        })
        .tooltip(Tip::new(name).build())
        .child(glyph)
}

/// A part of the titlebar's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// The app's button.
    App,
    /// The sidebar's toggle.
    Sidebar,
    /// The drag area, taking the room left.
    Drag,
    /// A window button.
    Caption(Caption),
}

/// The titlebar's parts, left to right, each beside the next: the drag area between the
/// buttons, never under them; the second window button maximises or restores.
const PARTS: [Part; 6] = [
    Part::App,
    Part::Sidebar,
    Part::Drag,
    Part::Caption(Caption::Minimise),
    Part::Caption(Caption::Maximise),
    Part::Caption(Caption::Close),
];

/// Returns the element of `part`, the window maximised as `maximised` says.
fn part(part: Part, (screen, maximised): (&Lights, bool), cx: &Context<'_, Lights>) -> AnyElement {
    let glass = Ground::Glass(screen.frame_alpha());
    match part {
        Part::App => app_button(screen, cx).into_any_element(),
        Part::Sidebar => sidebar_button(screen, cx).into_any_element(),
        Part::Drag => div()
            .id("drag")
            .window_control_area(WindowControlArea::Drag)
            .flex_1()
            .h_full()
            .into_any_element(),
        Part::Caption(Caption::Maximise | Caption::Restore) if maximised => {
            window_button(Caption::Restore, glass, cx).into_any_element()
        }
        Part::Caption(caption) => window_button(caption, glass, cx).into_any_element(),
    }
}

/// Returns the titlebar: its [`PARTS`] side by side, and the search field centred in the
/// window over the drag area.
pub(crate) fn titlebar(
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let glass = Ground::Glass(screen.frame_alpha());
    let maximised = window.is_maximized();
    div()
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::SPACE_4)
        .w_full()
        .h(theme::TITLEBAR)
        .pl(theme::SPACE_8)
        .children(PARTS.map(|each| part(each, (screen, maximised), cx)))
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

    /// Checks the titlebar's order: the buttons at the ends and the drag area once, between
    /// them, so it lies under no button and every button acts instead of moving the window.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_drag_area_lies_between_the_buttons() {
        let drags: Vec<usize> = PARTS
            .iter()
            .enumerate()
            .filter(|(_, each)| **each == Part::Drag)
            .map(|(at, _)| at)
            .collect();
        assert_eq!(drags, [2]);
        assert_eq!(PARTS[..2], [Part::App, Part::Sidebar]);
        assert!(
            PARTS[3..]
                .iter()
                .all(|each| matches!(each, Part::Caption(_)))
        );
    }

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
