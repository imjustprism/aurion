//! The text input and the number input: a 32 px field fill with no edge, a hairline in the
//! strong border colour while focused and red when its entry was refused.

use aurion_proto::LedCount;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    App, Context, Div, ElementId, Entity, Focusable as _, InteractiveElement as _, KeyDownEvent,
    ParentElement as _, Pixels, Rgba, ScrollEvent, Stateful, Styled, TextAlign, Window, div, px,
};

use crate::app::Lights;
use crate::icons::icon;
use crate::kit::ink::{Ground, IconState, icon_colour};
use crate::material;
use crate::palette::{Fill, fill, pal};
use crate::theme::{self, Face};
use crate::workspace::Direction;

/// Whether an input's entry is one it can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    /// The entry is acceptable, or not checked yet.
    Fine,
    /// The entry cannot be used; a line near the field says what to enter.
    Refused,
}

/// What an input holds, which decides its face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Script {
    /// Words and numbers, such as a profile's name, a query or an LED count: the sans face.
    Words,
    /// A hex colour: the mono face.
    Hex,
}

impl Script {
    /// Returns the face the input's text is set in.
    pub(crate) const fn face(self) -> Face {
        match self {
            Self::Words => Face::Ui,
            Self::Hex => Face::Data,
        }
    }
}

/// Why a number input's text is not a number it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumberError {
    /// Nothing was entered.
    Empty,
    /// The text is not a whole number written in digits.
    NotANumber,
    /// The number is past the most the field takes.
    AboveMax {
        /// The most it takes.
        max: LedCount,
    },
}

/// Returns the LED count `text` says, from 0 to `max`; spaces around it are allowed.
///
/// # Errors
///
/// Which of [`NumberError`] the text is.
pub(crate) fn parse_count(text: &str, max: LedCount) -> Result<LedCount, NumberError> {
    let digits = text.trim();
    if digits.is_empty() {
        return Err(NumberError::Empty);
    }
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(NumberError::NotANumber);
    }
    match digits.parse::<u16>() {
        Ok(count) if count <= max.value() => Ok(LedCount::clamped(count)),
        Ok(_) | Err(_) => Err(NumberError::AboveMax { max }),
    }
}

/// Returns the count one step `direction` from what `text` says, held from 0 to `max`; text
/// that is not a count steps from 0.
pub(crate) fn stepped(text: &str, direction: Direction, max: LedCount) -> LedCount {
    let from = parse_count(text, max).map_or(0, LedCount::value);
    LedCount::clamped(match direction {
        Direction::Up => from.saturating_add(1).min(max.value()),
        Direction::Down => from.saturating_sub(1),
    })
}

/// Returns the input over `state`, `width` wide, its text set as `script` says, red-edged when
/// `entry` was refused.
pub(crate) fn text_input(
    (state, entry, script): (&Entity<InputState>, Entry, Script),
    width: Pixels,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    let input = script
        .face()
        .apply(Input::new(state), cx)
        .appearance(true)
        .bordered(false);
    let input = <Input as Styled>::h_full(input)
        .py(px(0.))
        .px(theme::SPACE_12)
        .rounded(theme::RADIUS)
        .text_color(pal(cx).text)
        .text_align(TextAlign::Left);
    div()
        .id(("field", state.entity_id()))
        .w(width)
        .h(theme::FIELD)
        .flex_shrink_0()
        .rounded(theme::RADIUS)
        .border(theme::HAIRLINE)
        .bg(fill(pal(cx), Fill::Control))
        .border_color(match (entry, focused) {
            (Entry::Refused, _) => pal(cx).red,
            (Entry::Fine, true) => pal(cx).border_strong,
            (Entry::Fine, false) => gpui_kit::transparent_black().into(),
        })
        .child(input)
}

/// Whether a field on the frame holds the keyboard or the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Focus {
    /// Neither: the quiet frame fill and the icon at rest.
    Rest,
    /// Focused or hovered: the control fill and the icon in the text colour.
    Held,
}

/// Returns a search field on the see-through frame painted at `alpha`, keyed `id`.
///
/// It is 32 px tall, 8 px round, with no edge, the frame fill at rest and the control fill
/// when `focus` is held, the magnifier at its left; the caller adds its text. Both search
/// fields are this one, so they cannot drift.
pub(crate) fn frame_search(
    id: impl Into<ElementId>,
    (alpha, focus): (f32, Focus),
    cx: &App,
) -> Stateful<Div> {
    let (ground, ink) = frame_look((alpha, focus), cx);
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(theme::SPACE_8)
        .h(theme::FIELD)
        .px(theme::SPACE_12)
        .flex_shrink_0()
        .rounded(theme::RADIUS)
        .bg(ground)
        .text_color(ink)
        .child(icon(IconName::Search, theme::ICON))
}

/// Returns the fill and the icon colour of a field on the frame painted at `alpha`, as `focus`
/// says: the frame fill and the icon at rest, or the control fill and the text colour.
pub(crate) fn frame_look((alpha, focus): (f32, Focus), cx: &App) -> (Rgba, Rgba) {
    let (ground, ink) = match focus {
        Focus::Rest => (Fill::Frame, IconState::Rest),
        Focus::Held => (Fill::Control, IconState::Hover),
    };
    (
        fill(pal(cx), ground),
        icon_colour(pal(cx), Ground::Glass(alpha), ink),
    )
}

/// Returns a search input over `state` on the frame painted at `alpha`, `width` wide: the
/// frame's search field holding the input, `placeholder` in it while it is empty.
pub(crate) fn frame_input(
    (state, placeholder): (&Entity<InputState>, &'static str),
    (width, alpha): (Pixels, f32),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    let held = state.read(cx).focus_handle(cx).is_focused(window);
    let focus = if held { Focus::Held } else { Focus::Rest };
    let empty = state.read(cx).value().is_empty();
    let input = Face::Ui
        .apply(Input::new(state), cx)
        .appearance(false)
        .bordered(false);
    let input = <Input as Styled>::h_full(input)
        .w_full()
        .p(px(0.))
        .text_color(pal(cx).text);
    let (fill, ink) = frame_look((alpha, Focus::Held), cx);
    frame_search(("settings-search", state.entity_id()), (alpha, focus), cx)
        .w(width)
        .hover(move |style| style.bg(fill).text_color(ink))
        .child(
            div()
                .relative()
                .flex()
                .items_center()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(input)
                .children(empty.then(|| {
                    frame_placeholder(placeholder, alpha, cx)
                        .absolute()
                        .left_0()
                        .right_0()
                })),
        )
}

/// Returns `words` as a search field's placeholder on the frame painted at `alpha`, in the
/// quiet text tone, raised only as far as it must be to read.
pub(crate) fn frame_placeholder(words: &'static str, alpha: f32, cx: &App) -> Div {
    Face::Ui
        .apply(div(), cx)
        .truncate()
        .text_color(material::glass_placeholder(pal(cx), alpha))
        .child(words)
}

/// Returns a number input over `state`: a text input whose Up and Down keys and scroll wheel
/// call `step` with the direction.
pub(crate) fn number_input(
    field: (&Entity<InputState>, Entry),
    width: Pixels,
    step: impl Fn(&mut Lights, Direction, &mut Window, &mut Context<'_, Lights>) + Copy + 'static,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    text_input((field.0, field.1, Script::Words), width, window, cx)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, win, cx| {
            let direction = match event.keystroke.key.as_str() {
                "up" => Direction::Up,
                "down" => Direction::Down,
                _ => return,
            };
            step(this, direction, win, cx);
            cx.stop_propagation();
        }))
        .on_scroll(cx.listener(move |this, event: &ScrollEvent, win, cx| {
            let rise = event.delta.pixel_delta(theme::ROW).y;
            if rise != px(0.) {
                let direction = if rise > px(0.) {
                    Direction::Up
                } else {
                    Direction::Down
                };
                step(this, direction, win, cx);
            }
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks each input's face: words and counts in the sans face, a hex colour in mono.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_hex_is_typed_in_mono() {
        assert_eq!(Script::Words.face(), Face::Ui);
        assert_eq!(Script::Hex.face(), Face::Data);
    }

    /// Checks that whole numbers from 0 to the maximum are taken, with spaces.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn counts_in_range_are_taken() {
        let max = LedCount::clamped(1024);
        assert_eq!(parse_count("0", max), Ok(LedCount::clamped(0)));
        assert_eq!(parse_count(" 27 ", max), Ok(LedCount::clamped(27)));
        assert_eq!(parse_count("1024", max), Ok(LedCount::clamped(1024)));
    }

    /// Checks that each kind of bad entry is refused with its reason.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn bad_counts_are_refused() {
        let max = LedCount::clamped(1024);
        let above = Err(NumberError::AboveMax { max });
        assert_eq!(parse_count("1025", max), above);
        assert_eq!(parse_count("70000", max), above);
        assert_eq!(parse_count("-1", max), Err(NumberError::NotANumber));
        assert_eq!(parse_count("+5", max), Err(NumberError::NotANumber));
        assert_eq!(parse_count("2.5", max), Err(NumberError::NotANumber));
        assert_eq!(parse_count("ten", max), Err(NumberError::NotANumber));
        assert_eq!(parse_count("  ", max), Err(NumberError::Empty));
    }

    /// Checks that stepping moves by one and holds at both ends, and steps bad text from 0.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn steps_hold_in_range() {
        let max = LedCount::clamped(60);
        assert_eq!(stepped("27", Direction::Up, max), LedCount::clamped(28));
        assert_eq!(stepped("27", Direction::Down, max), LedCount::clamped(26));
        assert_eq!(stepped("60", Direction::Up, max), LedCount::clamped(60));
        assert_eq!(stepped("0", Direction::Down, max), LedCount::clamped(0));
        assert_eq!(stepped("ten", Direction::Up, max), LedCount::clamped(1));
    }
}
