//! A shortcut such as `Ctrl+B`: as a key cap on a hairline in tooltips, and as muted text at
//! the right of a menu row.

use gpui_kit::{AnyElement, App, Div, IntoElement as _, ParentElement as _, Styled as _, div};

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

/// Returns `keys` as a menu row shows them at its right: small, muted,
/// kept clear of the label.
pub(crate) fn shortcut(keys: &'static str, cx: &App) -> AnyElement {
    Face::Small
        .apply(div(), cx)
        .flex_shrink_0()
        .pl(theme::SPACE_12)
        .text_color(pal(cx).text_3)
        .child(keys)
        .into_any_element()
}
