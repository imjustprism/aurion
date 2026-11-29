//! The empty state: one line saying why there is nothing, and one quiet way forward.

use gpui_kit::base::Button;
use gpui_kit::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use crate::theme::{self, Face};

/// Returns `line` with `action` under it, left-aligned.
pub(crate) fn empty_state(line: impl Into<SharedString>, action: Option<Button>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::SPACE_8)
        .child(Face::Ui.apply(div(), cx).child(line.into()))
        .children(action)
}
