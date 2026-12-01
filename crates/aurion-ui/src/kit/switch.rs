//! The switch: a 28 by 16 px track whose knob sits right, on the text colour, when it is on.

use gpui_kit::base::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, InteractiveElement as _, ParentElement as _, Pixels, Styled as _, div, px};

use crate::palette::{Fill, fill, pal};
use crate::selection::Selection;
use crate::theme;

/// The switch's width.
const SWITCH_WIDTH: Pixels = px(28.);
/// The switch's height.
const SWITCH_HEIGHT: Pixels = px(16.);
/// The inset of the switch's knob from its edge.
const SWITCH_INSET: Pixels = px(3.);

/// Returns a switch named `name`, on when `state` is selected; the caller adds what it does.
pub(crate) fn switch(id: &'static str, name: &'static str, state: Selection, cx: &App) -> Button {
    let on = state.is_selected();
    let knob = SWITCH_HEIGHT - SWITCH_INSET * 2.;
    Button::new(id)
        .accessibility_label(name)
        .selected(on)
        .flex_shrink_0()
        .w(SWITCH_WIDTH)
        .h(SWITCH_HEIGHT)
        .px(SWITCH_INSET - theme::HAIRLINE)
        .cursor_pointer()
        .rounded_full()
        .border(theme::HAIRLINE)
        .map(|switch| {
            if on {
                switch
                    .justify_end()
                    .bg(pal(cx).text)
                    .border_color(pal(cx).text)
            } else {
                switch
                    .justify_start()
                    .bg(fill(pal(cx), Fill::Control))
                    .border_color(pal(cx).control)
            }
        })
        .focus_visible(|style| style.border_color(pal(cx).border_strong))
        .child(
            div()
                .size(knob)
                .rounded_full()
                .bg(if on { pal(cx).center } else { pal(cx).text_3 }),
        )
}
