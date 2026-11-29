//! The select: a trigger showing the chosen value, and a flat menu of the options under it.
//!
//! It takes keyboard navigation and type-ahead. It is our own popover, since gpui-component's carries a
//! shadow and a slide.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::{
    ClickEvent, Context, Div, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
};

use crate::app::Lights;
use crate::icons::icon;
use crate::kit::popover::popover;
use crate::kit::row::menu_row;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// How long typed letters keep adding to one search before a new one starts.
const TYPE_AHEAD_PAUSE: Duration = Duration::from_millis(1000);

/// Whether a select's menu shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Open {
    /// Only the trigger shows.
    Shut,
    /// The menu shows under the trigger.
    Shown,
}

/// What a key did to a select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Nothing; the key is someone else's.
    Ignored,
    /// The menu opened, closed or moved its highlight.
    Moved,
    /// Option `index` was chosen; the menu is shut.
    Picked(usize),
}

/// The menu's keyboard state: open or not, the highlighted option and the letters typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listing {
    /// Whether the menu shows.
    pub(crate) open: Open,
    /// The option the keyboard is on.
    highlight: usize,
    /// The letters typed for type-ahead, lower case.
    typed: String,
    /// When the last letter was typed, as time since the preview clock's start.
    typed_at: Duration,
}

impl Listing {
    /// Returns a shut menu.
    pub(crate) const fn new() -> Self {
        Self {
            open: Open::Shut,
            highlight: 0,
            typed: String::new(),
            typed_at: Duration::ZERO,
        }
    }

    /// Opens the menu on `chosen`, or shuts it.
    pub(crate) fn toggle(&mut self, chosen: usize) {
        self.open = match self.open {
            Open::Shut => Open::Shown,
            Open::Shown => Open::Shut,
        };
        self.highlight = chosen;
    }

    /// Returns what `key`, pressed at `now`, does to a select over `labels` with `chosen`.
    pub(crate) fn key(
        &mut self,
        key: &str,
        (labels, chosen): (&[SharedString], usize),
        now: Duration,
    ) -> Step {
        let last = labels.len().saturating_sub(1);
        match (self.open, key) {
            (Open::Shut, "enter" | "space" | "down" | "up") => {
                self.toggle(chosen);
                Step::Moved
            }
            (Open::Shown, "escape" | "tab") => {
                self.open = Open::Shut;
                Step::Moved
            }
            (Open::Shown, "enter" | "space") => {
                self.open = Open::Shut;
                Step::Picked(self.highlight.min(last))
            }
            (Open::Shown, "down") => {
                self.highlight = (self.highlight + 1).min(last);
                Step::Moved
            }
            (Open::Shown, "up") => {
                self.highlight = self.highlight.saturating_sub(1);
                Step::Moved
            }
            (open, typed) if typed.chars().count() == 1 => {
                if now.saturating_sub(self.typed_at) > TYPE_AHEAD_PAUSE {
                    self.typed.clear();
                }
                self.typed_at = now;
                self.typed.push_str(&typed.to_lowercase());
                let from = match open {
                    Open::Shut => chosen,
                    Open::Shown => self.highlight,
                };
                let Some(found) = type_ahead(labels, &self.typed, from) else {
                    return Step::Moved;
                };
                match open {
                    Open::Shut => Step::Picked(found),
                    Open::Shown => {
                        self.highlight = found;
                        Step::Moved
                    }
                }
            }
            (Open::Shut | Open::Shown, _) => Step::Ignored,
        }
    }
}

/// Returns the first of `labels` starting with `typed`, ignoring case, searching from `from`:
/// after it for a single letter, so pressing one letter again cycles, and from it otherwise.
pub(crate) fn type_ahead(labels: &[SharedString], typed: &str, from: usize) -> Option<usize> {
    let count = labels.len();
    let start = usize::from(typed.chars().count() == 1);
    (start..count + start)
        .map(|offset| (from + offset) % count.max(1))
        .find(|&index| {
            labels
                .get(index)
                .is_some_and(|label| label.to_lowercase().starts_with(typed))
        })
}

/// A select's state: its trigger's focus and its menu.
pub(crate) struct SelectState {
    /// The trigger's focus handle; keys reach the select through it.
    pub(crate) focus: FocusHandle,
    /// The menu.
    pub(crate) listing: Listing,
}

impl SelectState {
    /// Returns a shut select focused through `focus`.
    pub(crate) const fn new(focus: FocusHandle) -> Self {
        Self {
            focus,
            listing: Listing::new(),
        }
    }
}

/// How a select reaches its state in the root view, and what choosing an option does.
#[derive(Clone, Copy)]
pub(crate) struct Wiring {
    /// Returns the select's state.
    pub(crate) state: fn(&mut Lights) -> &mut SelectState,
    /// Chooses option `index`.
    pub(crate) pick: fn(&mut Lights, usize, &mut Window, &mut Context<'_, Lights>),
}

/// Applies `step` to the select `wiring` reaches.
fn apply(
    step: Step,
    wiring: Wiring,
    this: &mut Lights,
    win: &mut Window,
    cx: &mut Context<'_, Lights>,
) {
    match step {
        Step::Ignored => return,
        Step::Moved => {}
        Step::Picked(index) => (wiring.pick)(this, index, win, cx),
    }
    cx.stop_propagation();
    cx.notify();
}

/// Returns the open menu of a select over `labels`.
fn menu(
    id: &'static str,
    (labels, chosen): (&[SharedString], usize),
    (wiring, highlight): (Wiring, usize),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let rows = labels.iter().enumerate().map(|(index, label)| {
        let key = ElementId::NamedInteger(id.into(), u64::try_from(index).unwrap_or(0));
        let states = (
            Selection::of(&index, &chosen),
            Selection::of(&index, &highlight),
        );
        menu_row(&key, (None, label.clone()), states, screen, cx).on_click(cx.listener(
            move |this, _: &ClickEvent, win, cx| {
                (wiring.state)(this).listing.open = Open::Shut;
                apply(Step::Picked(index), wiring, this, win, cx);
            },
        ))
    });
    deferred(
        anchored().snap_to_window_with_margin(theme::SPACE_8).child(
            popover(cx)
                .mt(theme::SPACE_4)
                .on_mouse_down_out(cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    (wiring.state)(this).listing.open = Open::Shut;
                    cx.notify();
                }))
                .children(rows),
        ),
    )
    .with_priority(1)
}

/// Returns the select `id` over `labels` with `chosen` showing, its state `state`, wired by
/// `wiring`.
pub(crate) fn select(
    id: &'static str,
    (labels, chosen): (Vec<SharedString>, usize),
    (state, wiring): (&SelectState, Wiring),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Div {
    let value = labels.get(chosen).cloned().unwrap_or_default();
    let keyed = labels.clone();
    let trigger = Face::Ui
        .apply(Button::new(id), cx)
        .accessibility_label(value.clone())
        .track_focus(&state.focus)
        .w_full()
        .h(theme::FIELD)
        .px(theme::SPACE_8)
        .gap(theme::SPACE_6)
        .justify_between()
        .rounded(theme::RADIUS)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .bg(pal(cx).field)
        .cursor_pointer()
        .hover(|style| style.border_color(pal(cx).border_strong))
        .focus_visible(|style| style.border_color(pal(cx).border_strong))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            (wiring.state)(this).listing.toggle(chosen);
            cx.notify();
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, win, cx| {
            let now = cx
                .background_executor()
                .now()
                .saturating_duration_since(this.epoch);
            let key = event.keystroke.key.as_str();
            let step = (wiring.state)(this).listing.key(key, (&keyed, chosen), now);
            apply(step, wiring, this, win, cx);
        }))
        .child(div().flex_1().min_w_0().truncate().child(value))
        .child(
            div()
                .text_color(pal(cx).text_3)
                .child(icon(IconName::ChevronDown, theme::SMALL_ICON)),
        );
    let open = (state.listing.open == Open::Shown).then(|| {
        menu(
            id,
            (&labels, chosen),
            (wiring, state.listing.highlight),
            screen,
            cx,
        )
    });
    div().flex().flex_col().child(trigger).children(open)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the labels of the tests.
    fn labels() -> Vec<SharedString> {
        ["System", "Dark", "Light", "Slate"]
            .map(SharedString::from)
            .to_vec()
    }

    /// Checks type-ahead: a letter finds the next match after the start and cycles, longer
    /// typing matches from the start, case is ignored, and no match gives none.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn type_ahead_finds_prefixes() {
        let labels = labels();
        assert_eq!(type_ahead(&labels, "l", 0), Some(2));
        assert_eq!(type_ahead(&labels, "s", 0), Some(3));
        assert_eq!(type_ahead(&labels, "s", 3), Some(0));
        assert_eq!(type_ahead(&labels, "sl", 3), Some(3));
        assert_eq!(type_ahead(&labels, "da", 0), Some(1));
        assert_eq!(type_ahead(&labels, "x", 0), None);
        assert_eq!(type_ahead(&[], "a", 0), None);
    }

    /// Checks the keys: Down opens on the chosen option and moves, Enter picks and shuts,
    /// Escape shuts, letters pick while shut and move while open, and other keys pass.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn keys_drive_the_menu() {
        let labels = labels();
        let at = Duration::from_millis;
        let mut listing = Listing::new();
        assert_eq!(listing.key("down", (&labels, 1), at(0)), Step::Moved);
        assert_eq!(listing.open, Open::Shown);
        assert_eq!(listing.key("down", (&labels, 1), at(0)), Step::Moved);
        assert_eq!(listing.key("down", (&labels, 1), at(0)), Step::Moved);
        assert_eq!(listing.key("down", (&labels, 1), at(0)), Step::Moved);
        assert_eq!(listing.key("enter", (&labels, 1), at(0)), Step::Picked(3));
        assert_eq!(listing.open, Open::Shut);
        assert_eq!(listing.key("l", (&labels, 1), at(0)), Step::Picked(2));
        assert_eq!(listing.key("left", (&labels, 1), at(0)), Step::Ignored);
        listing.toggle(0);
        assert_eq!(listing.key("s", (&labels, 0), at(5000)), Step::Moved);
        assert_eq!(
            listing.key("enter", (&labels, 0), at(5000)),
            Step::Picked(3)
        );
        listing.toggle(0);
        assert_eq!(listing.key("escape", (&labels, 0), at(0)), Step::Moved);
        assert_eq!(listing.open, Open::Shut);
    }
}
