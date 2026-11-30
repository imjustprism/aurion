//! The colour swatch, the colour dot and the theme preview chips.

use aurion_core::Rgb8;
use gpui_kit::base::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Div, ElementId, FocusHandle, Hsla, InteractiveElement as _, ParentElement as _, Pixels,
    Rgba, StatefulInteractiveElement as _, Styled as _, div, px,
};

use crate::colour;
use crate::kit::tooltip::Tip;
use crate::palette::{Palette, contrast, pal};
use crate::selection::Selection;
use crate::theme;

/// The contrast with the panel below which a swatch gets a hairline edge, so a colour close
/// to the panel, such as white on a light theme, still shows where it is.
const EDGE_BELOW: f32 = 1.6;
/// A preview chip's side.
const CHIP: f32 = 10.;

/// Returns whether a swatch of `colour` on `surface` needs a hairline edge to be seen.
fn needs_edge(colour: Rgb8, surface: Rgb8) -> bool {
    contrast(colour, surface) < EDGE_BELOW
}

/// Returns a 16 px swatch keyed `id` of `colour` named `name`, focused through `focus`.
///
/// It is ringed in the text colour with a 1 px gap when `chosen`, and edged with a hairline
/// when it is close to the panel; the caller adds what it does.
pub(crate) fn swatch(
    (id, name, colour): (ElementId, &'static str, Rgb8),
    focus: &FocusHandle,
    chosen: Selection,
    cx: &App,
) -> Button {
    let ring = if chosen.is_selected() {
        pal(cx).text
    } else {
        gpui_kit::transparent_black().into()
    };
    let edged = needs_edge(colour, colour::from_rgba(pal(cx).panel));
    Button::new(id)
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
                .bg(colour::to_hsla(colour))
                .when(edged, |inner| {
                    inner
                        .border(theme::HAIRLINE)
                        .border_color(pal(cx).border_strong)
                }),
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

/// Returns a row of chips previewing `palette`: its centre, panel, text and second text, each
/// a small square edged in the active theme's strong border.
pub(crate) fn chips(palette: &Palette, cx: &App) -> Div {
    let chip = |fill: Rgba| {
        div()
            .size(px(CHIP))
            .rounded(theme::RADIUS_SMALL)
            .border(theme::HAIRLINE)
            .border_color(pal(cx).border_strong)
            .bg(fill)
    };
    div()
        .flex()
        .flex_shrink_0()
        .gap(theme::SPACE_2)
        .children([palette.center, palette.panel, palette.text, palette.text_2].map(chip))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks which swatches get an edge: white on a light panel and black on a dark one do;
    /// red on either and white on a dark one do not.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn colours_close_to_the_panel_get_an_edge() {
        let light = Rgb8::new(0xFA, 0xFA, 0xFA);
        let dark = Rgb8::new(0x0A, 0x0A, 0x0A);
        let (white, black, red) = (
            Rgb8::new(255, 255, 255),
            Rgb8::BLACK,
            Rgb8::new(255, 59, 59),
        );
        assert!(needs_edge(white, light));
        assert!(needs_edge(black, dark));
        assert!(!needs_edge(red, light));
        assert!(!needs_edge(red, dark));
        assert!(!needs_edge(white, dark));
    }
}
