//! Section headers, key and value rows, and the divider between sections.

use gpui_kit::{
    AnyElement, App, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};

use crate::palette::pal;
use crate::theme::{self, Face};

/// Returns a 24 px section header: `title` on the left, `action` on the right when given.
pub(crate) fn section_header(title: &'static str, action: Option<AnyElement>, cx: &App) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h(theme::LINE)
        .child(Face::Heading.apply(div(), cx).child(title))
        .children(action)
}

/// Returns a section: its header, then `content`, with the section padding.
pub(crate) fn section(
    title: &'static str,
    action: Option<AnyElement>,
    content: impl IntoElement,
    cx: &App,
) -> Div {
    padded()
        .flex()
        .flex_col()
        .gap(theme::SPACE_6)
        .child(section_header(title, action, cx))
        .child(content)
}

/// Returns an empty box with a section's padding, for a section whose rows carry their own
/// labels.
pub(crate) fn padded() -> Div {
    div()
        .px(theme::SPACE_12)
        .py(theme::SPACE_8 + theme::SPACE_2)
}

/// Returns one key and value row: `name`, then `value` at the right.
pub(crate) fn key_value(name: &'static str, value: impl Into<SharedString>, cx: &App) -> Div {
    key_row(name, (value.into(), Face::Small), cx)
}

/// Returns one key and value row whose value is an id, such as a USB id, set in mono.
pub(crate) fn key_code(name: &'static str, value: impl Into<SharedString>, cx: &App) -> Div {
    key_row(name, (value.into(), Face::Data), cx)
}

/// Returns one key and value row: `name`, then `value` set in `face` at the right.
fn key_row(name: &'static str, (value, face): (SharedString, Face), cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_12)
        .h(theme::LINE)
        .child(Face::Small.apply(div(), cx).flex_shrink_0().child(name))
        .child(
            face.apply(div(), cx)
                .text_color(pal(cx).text)
                .min_w_0()
                .truncate()
                .child(value),
        )
}

/// Returns a 1 px divider across its parent in the border colour.
pub(crate) fn divider(cx: &App) -> Div {
    div()
        .w_full()
        .h(theme::HAIRLINE)
        .flex_shrink_0()
        .bg(pal(cx).border)
}
