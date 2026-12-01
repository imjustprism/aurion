//! A shortcut such as `Ctrl+B`, written `Ctrl B` in the key hint face: as a key cap on a
//! hairline in tooltips, and as quiet text at the right of a menu row.

use gpui_kit::{AnyElement, App, Div, IntoElement as _, ParentElement as _, Styled as _, div};

use crate::palette::pal;
use crate::theme::{self, Face};

/// Returns the key cap for `keys`.
pub(crate) fn kbd(keys: &'static str, cx: &App) -> Div {
    Face::Key
        .apply(div(), cx)
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(theme::BADGE)
        .px(theme::SPACE_4)
        .rounded(theme::RADIUS_SMALL)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border_strong)
        .child(spaced(keys))
}

/// Returns `keys` with each plus sign as a space, as a shortcut is written: `Ctrl K`.
pub(crate) fn spaced(keys: &'static str) -> String {
    keys.replace('+', " ")
}

/// Returns `keys` as a shortcut at the right of a menu row: the key hint face, the keys split
/// by spaces.
pub(crate) fn shortcut(keys: &'static str, cx: &App) -> AnyElement {
    Face::Key
        .apply(div(), cx)
        .flex_shrink_0()
        .pl(theme::SPACE_12)
        .child(spaced(keys))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a shortcut is written with spaces between its keys, a lone key as it is.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn shortcuts_are_spaced() {
        assert_eq!(spaced("Ctrl+Shift+P"), "Ctrl Shift P");
        assert_eq!(spaced("Ctrl+,"), "Ctrl ,");
        assert_eq!(spaced("Escape"), "Escape");
    }
}
