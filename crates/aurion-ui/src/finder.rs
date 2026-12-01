//! The command palette: a floating layer over a dimmed window, a query over every action of
//! [`crate::actions`], best matches first, each with its shortcut as a key hint.
//!
//! Up and Down move the highlight, Enter runs it, Escape or a press outside closes it. Each
//! keystroke scores at most every listed action against a query of at most
//! [`crate::actions::MAX_QUERY`] characters, and shows at most [`MAX_SHOWN`] of them.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseDownEvent, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div,
    point, px,
};

use crate::actions::{self, Action, score};
use crate::app::Lights;
use crate::icons::icon;
use crate::kit::empty::empty_state;
use crate::kit::ink::{Ground, IconState, icon_colour};
use crate::kit::{
    kbd::shortcut,
    popover::{Popover, popover},
    row::menu_row,
};
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme;
use crate::theme::Face;

/// The palette's width.
const WIDTH: f32 = 560.;
/// How far below the window's top the palette opens.
const TOP: f32 = 120.;
/// The query's row, a little taller than a list row.
const QUERY_ROW: f32 = 40.;
/// The veil over the window while the palette is open: black at this share.
const VEIL: Rgba = Rgba {
    r: 0.,
    g: 0.,
    b: 0.,
    a: 0.45,
};
/// The most actions shown at once.
const MAX_SHOWN: usize = 50;
/// The rows the list shows before it scrolls.
const ROWS: f32 = 10.;

/// The palette while it is open.
pub(crate) struct Finder {
    /// The query.
    input: Entity<InputState>,
    /// Every action on offer, with its words, listed when the palette opened.
    entries: Vec<(SharedString, Action)>,
    /// The actions the query matches, as positions in `entries`, best first.
    shown: Vec<usize>,
    /// The highlighted row, a position in `shown`.
    highlight: usize,
    /// The query's change subscription, held while the palette is open.
    _subscription: Subscription,
}

/// Returns the positions in `entries` that `query` matches, best first and in table order
/// among equals, at most [`MAX_SHOWN`].
pub(crate) fn matches(entries: &[(SharedString, Action)], query: &str) -> Vec<usize> {
    let mut scored: Vec<(u32, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(at, (label, _))| Some((score(label, query)?, at)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(MAX_SHOWN)
        .map(|(_, at)| at)
        .collect()
}

impl Lights {
    /// Opens the palette over every action on offer, its query focused.
    pub(crate) fn open_finder(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let entries = actions::listed(self, cx);
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Type a command"));
        let subscription =
            cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = input.read(cx).value();
                    if let Some(finder) = this.finder.as_mut() {
                        finder.shown = matches(&finder.entries, &query);
                        finder.highlight = 0;
                    }
                    cx.notify();
                }
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.finder = Some(Finder {
            shown: matches(&entries, ""),
            entries,
            input,
            highlight: 0,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Closes the palette, giving the focus back to the tree.
    fn close_finder(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.finder = None;
        window.focus(&self.focus.tree, cx);
        cx.notify();
    }

    /// Closes the palette and runs the action at `row` of its list.
    fn run_finder(&mut self, row: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let action = self.finder.as_ref().and_then(|finder| {
            let at = finder.shown.get(row)?;
            finder.entries.get(*at).map(|(_, action)| *action)
        });
        self.close_finder(window, cx);
        if let Some(action) = action {
            action.run(self, window, cx);
        }
    }

    /// Handles the palette's keys before its query does: Up, Down, Enter and Escape.
    fn on_finder_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(finder) = self.finder.as_mut() else {
            return;
        };
        let last = finder.shown.len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "up" => finder.highlight = finder.highlight.saturating_sub(1),
            "down" => finder.highlight = finder.highlight.saturating_add(1).min(last),
            "enter" => {
                let row = finder.highlight;
                self.run_finder(row, window, cx);
            }
            "escape" => self.close_finder(window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

/// Returns the palette's rows: each shown action with its icon, words and key cap.
fn rows(finder: &Finder, screen: &Lights, cx: &Context<'_, Lights>) -> Vec<AnyElement> {
    finder
        .shown
        .iter()
        .enumerate()
        .filter_map(|(row, at)| {
            let (label, action) = finder.entries.get(*at)?;
            let key = ElementId::NamedInteger("finder".into(), u64::try_from(row).unwrap_or(0));
            let caps = action.shortcut().map(|keys| shortcut(keys, cx));
            let states = (
                Selection::Unselected,
                Selection::of(&row, &finder.highlight),
            );
            let glyph = action.glyph(screen, cx);
            let line = menu_row(&key, (Some(glyph), label.clone(), caps), states, screen, cx)
                .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
                    this.run_finder(row, win, cx);
                }));
            Some(line.into_any_element())
        })
        .collect()
}

/// Returns the palette's query row: the search icon, the query with no field round it, and
/// the Escape hint.
fn query(open: &Finder, cx: &Context<'_, Lights>) -> impl IntoElement {
    let input = Face::Ui
        .apply(Input::new(&open.input), cx)
        .appearance(false)
        .bordered(false);
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_12)
        .h(px(QUERY_ROW))
        .px(theme::SPACE_8)
        .text_color(icon_colour(pal(cx), Ground::Solid, IconState::Rest))
        .child(icon(IconName::Search, theme::ICON))
        .child(div().flex_1().min_w_0().child(input))
        .child(
            Face::Key
                .apply(div(), cx)
                .text_color(pal(cx).text_3)
                .child("Esc"),
        )
}

/// Returns the palette while it is open, near the window's top over a veil.
pub(crate) fn finder(
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Option<AnyElement> {
    let open = screen.finder.as_ref()?;
    let left = ((f32::from(window.viewport_size().width) - WIDTH) / 2.).max(0.);
    let shown = rows(open, screen, cx);
    let list = if shown.is_empty() {
        div()
            .p(theme::SPACE_8)
            .child(empty_state("No action matches.", None, cx))
            .into_any_element()
    } else {
        div()
            .id("finder-list")
            .max_h(theme::ROW * ROWS)
            .overflow_y_scroll()
            .children(shown)
            .into_any_element()
    };
    let panel = popover(Popover::Finder, screen, cx)
        .w(px(WIDTH))
        .gap(theme::SPACE_4)
        .capture_key_down(cx.listener(|this, event: &KeyDownEvent, win, cx| {
            this.on_finder_key(event, win, cx);
        }))
        .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, win, cx| {
            this.close_finder(win, cx);
        }))
        .child(query(open, cx))
        .child(list);
    let size = window.viewport_size();
    let veil = div().w(size.width).h(size.height).bg(VEIL).occlude();
    Some(
        div()
            .child(
                deferred(anchored().position(point(px(0.), px(0.))).child(veil)).with_priority(3),
            )
            .child(
                deferred(anchored().position(point(px(left), px(TOP))).child(panel))
                    .with_priority(4),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::Nav;
    use aurion_core::EffectKind;

    /// Returns a small action table.
    fn entries() -> Vec<(SharedString, Action)> {
        [
            ("Go to All lights", Action::Go(Nav::Lights)),
            ("Toggle sidebar", Action::Sidebar),
            ("Set effect: Rainbow", Action::Effect(EffectKind::Rainbow)),
            (
                "Set effect: Breathing",
                Action::Effect(EffectKind::Breathing),
            ),
        ]
        .map(|(label, action)| (SharedString::from(label), action))
        .to_vec()
    }

    /// Checks the list: everything in table order for no query, the best match first, and
    /// nothing for a query no action matches.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn queries_order_the_list() {
        let table = entries();
        assert_eq!(matches(&table, ""), vec![0, 1, 2, 3]);
        assert_eq!(matches(&table, "rain"), vec![2, 3]);
        assert_eq!(matches(&table, "set b"), vec![3, 2]);
        assert_eq!(matches(&table, "zzz"), Vec::<usize>::new());
    }

    /// Checks the bound on work: a long table shows at most its cap, and a query longer than
    /// the cap is cut.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_list_is_bounded() {
        let many: Vec<(SharedString, Action)> = (0..500)
            .map(|n| (SharedString::from(format!("Action {n}")), Action::Palette))
            .collect();
        assert_eq!(matches(&many, "a").len(), MAX_SHOWN);
        let long = "a".repeat(10_000);
        assert_eq!(matches(&many, &long).len(), 0);
    }
}
