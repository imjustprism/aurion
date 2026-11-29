//! The colour swatch and the colour dot.

use gpui_kit::base::Button;
use gpui_kit::{
    App, Div, ElementId, FocusHandle, Hsla, InteractiveElement as _, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, div,
};

use crate::kit::tooltip::Tip;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme;

/// Returns a 16 px swatch of `colour` named `name`, focused through `focus`, ringed in the text
/// colour with a 1 px gap when `chosen`; the caller adds what it does.
pub(crate) fn swatch(
    (name, colour): (&'static str, Hsla),
    focus: &FocusHandle,
    chosen: Selection,
    cx: &App,
) -> Button {
    let ring = if chosen.is_selected() {
        pal(cx).text
    } else {
        gpui_kit::transparent_black().into()
    };
    Button::new(ElementId::Name(name.into()))
        .accessibility_label(name)
        .track_focus(focus)
        .tooltip(Tip::new(name).build())
        .size(theme::SWATCH + theme::SPACE_4)
        .p(theme::HAIRLINE)
        .rounded(theme::RADIUS)
        .border(theme::HAIRLINE)
        .border_color(ring)
        .cursor_pointer()
        .hover(|style| style.border_color(pal(cx).border_strong))
        .focus_visible(|style| style.border_color(pal(cx).border_strong))
        .child(
            div()
                .size(theme::SWATCH)
                .rounded(theme::RADIUS_SMALL)
                .bg(colour),
        )
}

/// Returns a round dot `size` across in `colour`.
pub(crate) fn colour_dot(colour: impl Into<Hsla>, size: Pixels) -> Div {
    div()
        .flex_shrink_0()
        .size(size)
        .rounded_full()
        .bg(colour.into())
}
