//! The popover frame menus and selects open in.

use gpui_kit::{App, Div, ElementId, InteractiveElement as _, Styled as _, div, px};

use crate::app::Lights;
use crate::palette::pal;
use crate::theme;

/// The least width of a popover.
const MIN_WIDTH: f32 = 168.;

/// Returns an empty popover keyed `key`: the raised centre fill inside a hairline, flat.
///
/// It fades in over the colour fade each time it opens and never slides. It occludes the
/// pointer, so a press on it never reaches a control drawn under it.
pub(crate) fn popover(key: impl Into<ElementId>, screen: &Lights, cx: &App) -> Div {
    div()
        .opacity(screen.fades.opening(&key.into(), screen.clock))
        .occlude()
        .flex()
        .flex_col()
        .min_w(px(MIN_WIDTH))
        .p(theme::SPACE_4)
        .rounded(theme::RADIUS_POPOVER)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .bg(pal(cx).center)
}
