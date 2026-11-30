//! The popover frame menus and selects open in.

use gpui_kit::{App, Div, InteractiveElement as _, Styled as _, div, px};

use crate::palette::pal;
use crate::theme;

/// The least width of a popover.
const MIN_WIDTH: f32 = 168.;

/// Returns an empty popover: the panel fill inside a hairline, flat, with no motion. It
/// occludes the pointer, so a press on it never reaches a control drawn under it.
pub(crate) fn popover(cx: &App) -> Div {
    div()
        .occlude()
        .flex()
        .flex_col()
        .min_w(px(MIN_WIDTH))
        .p(theme::SPACE_4)
        .rounded(theme::RADIUS_POPOVER)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .bg(pal(cx).panel)
}
