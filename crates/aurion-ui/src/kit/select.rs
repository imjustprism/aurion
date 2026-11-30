//! The select: a trigger showing the chosen value, and a flat menu of the options under it.
//!
//! Each option is a label and the value it stands for; choosing one hands the value to the
//! view. It takes keyboard navigation and type-ahead, and its menu scrolls past
//! [`MENU_ROWS`] rows. It is our own popover, since gpui-component's carries a shadow and a
//! slide.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, Keystroke, MouseDownEvent, ParentElement as _, Pixels, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, canvas, deferred, div, px,
};

use crate::app::Lights;
use crate::icons::icon;
use crate::kit::popover::{Popover, popover};
use crate::kit::row::menu_row;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// How long typed letters keep adding to one search before a new one starts.
const TYPE_AHEAD_PAUSE: Duration = Duration::from_millis(1000);
/// The rows a menu shows before it scrolls.
pub(crate) const MENU_ROWS: f32 = 10.;
/// What a trigger says while the selection holds several values.
pub(crate) const MIXED: &str = "Mixed";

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

/// Returns whether `keystroke` is a key alone or with Shift, which the select takes; a key
/// held with Ctrl, Alt or the platform key is a shortcut, which it leaves alone.
fn plain(keystroke: &Keystroke) -> bool {
    let held = keystroke.modifiers;
    !(held.control || held.alt || held.platform || held.function)
}

/// A select's state: its trigger's focus and its menu.
pub(crate) struct SelectState {
    /// The trigger's focus handle; keys reach the select through it.
    pub(crate) focus: FocusHandle,
    /// The menu.
    pub(crate) listing: Listing,
    /// The trigger's width when it was last laid out, which the menu takes; zero before.
    width: Rc<Cell<Pixels>>,
    /// How the trigger is drawn.
    look: Look,
}

/// How a select's trigger is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// A field: a hairline box in the field colour.
    Field,
    /// A list row led by this icon, with no box: the sidebar's profile chooser.
    Row(IconName),
}

impl SelectState {
    /// Returns a shut select focused through `focus`.
    pub(crate) fn new(focus: FocusHandle) -> Self {
        Self {
            focus,
            listing: Listing::new(),
            width: Rc::new(Cell::new(px(0.))),
            look: Look::Field,
        }
    }

    /// Returns this select with its trigger drawn as `look` says.
    #[must_use]
    pub(crate) const fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }
}

/// Returns what a select shows after a value's label, in its menu or on its trigger.
pub(crate) type Trail<T> = fn(T, &Lights, &App) -> AnyElement;

/// How a select reaches its state in the root view, what choosing a value does, and what it
/// shows beside its labels.
#[derive(Clone, Copy)]
pub(crate) struct Wiring<T> {
    /// Returns the select's state.
    pub(crate) state: fn(&mut Lights) -> &mut SelectState,
    /// Chooses a value.
    pub(crate) pick: fn(&mut Lights, T, &mut Window, &mut Context<'_, Lights>),
    /// What each menu row shows after its label, and what the trigger shows after the chosen
    /// value's; `None` for labels alone.
    pub(crate) trails: Option<(Trail<T>, Trail<T>)>,
    /// What the trigger says while no option is chosen, such as [`MIXED`].
    pub(crate) none: &'static str,
}

/// Applies `step` to the select `wiring` reaches, whose options hold `values`.
fn apply<T: Copy + 'static>(
    step: Step,
    (wiring, values): (Wiring<T>, &[T]),
    this: &mut Lights,
    win: &mut Window,
    cx: &mut Context<'_, Lights>,
) {
    match step {
        Step::Ignored => return,
        Step::Moved => {}
        Step::Picked(index) => {
            if let Some(value) = values.get(index) {
                (wiring.pick)(this, *value, win, cx);
            }
        }
    }
    cx.stop_propagation();
    cx.notify();
}

/// The tallest a menu grows before it scrolls: [`MENU_ROWS`] rows inside the popover's
/// padding.
fn menu_height() -> Pixels {
    theme::ROW * MENU_ROWS + theme::SPACE_4 * 2.
}

/// Returns the open menu of a select over `options`, `chosen` checked and `highlight` filled.
fn menu<T: Copy + PartialEq + 'static>(
    id: &'static str,
    (options, chosen): (&[(SharedString, T)], Option<T>),
    (wiring, highlight, width): (Wiring<T>, usize, Pixels),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let values: Rc<[T]> = options.iter().map(|(_, value)| *value).collect();
    let rows = options.iter().enumerate().map(|(index, (label, value))| {
        let key = ElementId::NamedInteger(id.into(), u64::try_from(index).unwrap_or(0));
        let states = (
            Selection::of(&Some(*value), &chosen),
            Selection::of(&index, &highlight),
        );
        let trail = wiring.trails.map(|(row, _)| row(*value, screen, cx));
        let values = Rc::clone(&values);
        menu_row(&key, (None, label.clone(), trail), states, screen, cx).on_click(cx.listener(
            move |this, _: &ClickEvent, win, cx| {
                (wiring.state)(this).listing.open = Open::Shut;
                apply(Step::Picked(index), (wiring, &values), this, win, cx);
            },
        ))
    });
    deferred(
        anchored().snap_to_window_with_margin(theme::SPACE_8).child(
            popover(Popover::Select(id), screen, cx)
                .when(width > px(0.), |menu| menu.min_w(width).w(width))
                .id("select-menu")
                .mt(theme::SPACE_4)
                .max_h(menu_height())
                .overflow_y_scroll()
                .on_mouse_down_out(cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    (wiring.state)(this).listing.open = Open::Shut;
                    cx.notify();
                }))
                .children(rows),
        ),
    )
    .with_priority(1)
}

/// Returns the select `id` over `options` with `chosen` showing, or the words `wiring` gives
/// for none, such as [`MIXED`], when it is `None`; its state `state`, wired by `wiring`.
pub(crate) fn select<T: Copy + PartialEq + 'static>(
    id: &'static str,
    (options, chosen): (Vec<(SharedString, T)>, Option<T>),
    (state, wiring): (&SelectState, Wiring<T>),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Div {
    let at = options.iter().position(|(_, value)| Some(*value) == chosen);
    let shown = at.and_then(|index| options.get(index)).map_or_else(
        || SharedString::from(wiring.none),
        |(label, _)| label.clone(),
    );
    let at = at.unwrap_or(0);
    let keyed: Vec<SharedString> = options.iter().map(|(label, _)| label.clone()).collect();
    let values: Rc<[T]> = options.iter().map(|(_, each)| *each).collect();
    let trail = wiring
        .trails
        .zip(chosen)
        .map(|((_, trigger), picked)| trigger(picked, screen, cx));
    let trigger = Face::Ui
        .apply(Button::new(id), cx)
        .accessibility_label(shown.clone())
        .track_focus(&state.focus)
        .w_full()
        .px(theme::SPACE_8)
        .gap(theme::SPACE_6)
        .justify_between()
        .rounded(theme::RADIUS)
        .border(theme::HAIRLINE)
        .cursor_pointer();
    let (trigger, leading) = dressed(trigger, state.look, cx);
    let trigger = trigger
        .focus_visible(|style| style.border_color(pal(cx).border_strong))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            (wiring.state)(this).listing.toggle(at);
            cx.notify();
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, win, cx| {
            let now = cx
                .background_executor()
                .now()
                .saturating_duration_since(this.epoch);
            if !plain(&event.keystroke) {
                return;
            }
            let key = event.keystroke.key.as_str();
            let step = (wiring.state)(this).listing.key(key, (&keyed, at), now);
            apply(step, (wiring, &values), this, win, cx);
        }))
        .children(leading)
        .child(div().flex_1().min_w_0().truncate().child(shown))
        .children(trail)
        .child(
            div()
                .text_color(pal(cx).text_3)
                .child(icon(IconName::ChevronDown, theme::ICON)),
        );
    let open = (state.listing.open == Open::Shown).then(|| {
        menu(
            id,
            (&options, chosen),
            (wiring, state.listing.highlight, state.width.get()),
            screen,
            cx,
        )
    });
    let measured = Rc::clone(&state.width);
    let measure = canvas(
        move |bounds, _, _| measured.set(bounds.size.width),
        |_, (), _, _| {},
    );
    div()
        .relative()
        .flex()
        .flex_col()
        .child(measure.absolute().inset_0())
        .child(trigger)
        .children(open.map(|menu| div().child(menu)))
}

/// Returns `trigger` drawn as `look` says, with the icon a row look leads with.
fn dressed(trigger: Button, look: Look, cx: &App) -> (Button, Option<Div>) {
    match look {
        Look::Field => (
            trigger
                .h(theme::FIELD)
                .border_color(pal(cx).border)
                .bg(pal(cx).field)
                .hover(|style| style.border_color(pal(cx).border_strong)),
            None,
        ),
        Look::Row(glyph) => (
            trigger
                .h(theme::LIST_ROW)
                .gap(theme::SPACE_8)
                .border_color(gpui_kit::transparent_black())
                .hover(|style| style.bg(pal(cx).elevated)),
            Some(
                div()
                    .flex_shrink_0()
                    .text_color(pal(cx).text_2)
                    .child(icon(glyph, theme::ICON)),
            ),
        ),
    }
}

/// Returns a select `id` of plain labels over `options`, saying [`MIXED`] while none is
/// chosen; its state is `current`, which `state` reaches, and `pick` chooses a value.
pub(crate) fn labelled<T: Copy + PartialEq + 'static>(
    id: &'static str,
    (options, chosen): (Vec<(&'static str, T)>, Option<T>),
    (current, wiring): (&SelectState, Wiring<T>),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Div {
    let options = options
        .into_iter()
        .map(|(label, value)| (SharedString::from(label), value))
        .collect();
    select(id, (options, chosen), (current, wiring), screen, cx)
}

/// Returns the wiring of a select of plain labels: its state reached by `state`, values chosen
/// by `pick`, [`MIXED`] while none is chosen.
pub(crate) const fn wired<T>(
    state: fn(&mut Lights) -> &mut SelectState,
    pick: fn(&mut Lights, T, &mut Window, &mut Context<'_, Lights>),
) -> Wiring<T> {
    Wiring {
        state,
        pick,
        trails: None,
        none: MIXED,
    }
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

    /// Checks which keys reach the select: a letter alone or with Shift does; one held with
    /// Ctrl, Alt or the platform key is a shortcut and does not, so Ctrl+A never picks.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn shortcuts_pass_by() {
        assert!(plain(&Keystroke::parse("a").unwrap()));
        assert!(plain(&Keystroke::parse("shift-a").unwrap()));
        assert!(!plain(&Keystroke::parse("ctrl-a").unwrap()));
        assert!(!plain(&Keystroke::parse("alt-1").unwrap()));
        assert!(!plain(&Keystroke::parse("ctrl-b").unwrap()));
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
