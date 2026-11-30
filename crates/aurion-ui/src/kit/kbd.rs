//! The key cap: a shortcut such as `Ctrl+B` in small mono type on a hairline.

use gpui_kit::{App, Div, ParentElement as _, Styled as _, div};

use crate::palette::pal;
use crate::theme::{self, Face};

/// Returns the key cap for `keys`.
pub(crate) fn kbd(keys: &'static str, cx: &App) -> Div {
    Face::Badge
        .apply(div(), cx)
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(theme::BADGE)
        .px(theme::SPACE_4)
        .rounded(theme::RADIUS_SMALL)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border_strong)
        .child(keys)
}
