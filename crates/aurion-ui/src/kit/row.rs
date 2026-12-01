//! The list row: 32 px, an icon, a name and a trailing slot, bright while hovered or chosen
//! and on the selected fill while chosen, indented when nested; and the menu row inside a
//! popover.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, InteractiveElement as _, ParentElement as _,
    SharedString, Stateful, Styled as _, div,
};

use crate::app::Lights;
use crate::fade::End;
use crate::icons::icon;
use crate::kit::ink::{Ground, icon_ink_on, label_ink, lit};
use crate::palette::{Fill, fill, pal};
use crate::selection::Selection;
use crate::theme::{self, Face};

/// Whether a row's content changes with the pointer over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Response {
    /// It brightens over a fade while hovered.
    Fade,
    /// It looks the same hovered or not, so no fade runs: its brightness is its selection's.
    Still,
}

/// Returns a row at tree `depth` keyed `id`, holding what `content` makes for its brightness,
/// fading while hovered as `response` says; inset from its list's edges and indented by its
/// depth, with no guide line.
pub(crate) fn list_row(
    (id, depth, response): (&ElementId, u8, Response),
    chosen: Selection,
    content: impl FnOnce(f32) -> Div,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    let indent = theme::INDENT * f32::from(depth);
    let (row, level) = match response {
        Response::Fade => lit(div().id(id.clone()), id, chosen, screen, cx),
        Response::Still => (div().id(id.clone()), End::from(chosen).level()),
    };
    row.relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::SPACE_8)
        .h(theme::ROW)
        .mx(theme::SPACE_8)
        .pl(theme::SPACE_8 + indent)
        .pr(theme::SPACE_8)
        .rounded(theme::RADIUS)
        .when(chosen.is_selected(), |row| {
            row.bg(fill(pal(cx), Fill::Selected))
        })
        .cursor_pointer()
        .child(content(level))
}

/// Returns the content box of a row: its parts in a line, taking the row's width.
pub(crate) fn row_content() -> Div {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(theme::SPACE_8)
}

/// Returns a row's icon, `glyph`, in the icon colour `level` bright.
pub(crate) fn row_icon(glyph: IconName, level: f32, cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .text_color(icon_ink_on(level, Ground::Solid, cx))
        .child(icon(glyph, theme::ICON))
}

/// Returns a row's name in the label colour `level` bright, taking the room left.
pub(crate) fn row_name(name: impl Into<SharedString>, level: f32, cx: &App) -> Div {
    Face::Ui
        .apply(div(), cx)
        .flex_1()
        .min_w_0()
        .truncate()
        .text_color(label_ink(level, cx))
        .child(name.into())
}

/// Returns a popover row keyed `id`: `leading` when given, `label`, `trail` when given, and a
/// check when it is the `chosen` one; filled while `highlight` is on it from the keyboard. The
/// caller adds what it does.
pub(crate) fn menu_row(
    id: &ElementId,
    (leading, label, trail): (Option<IconName>, SharedString, Option<AnyElement>),
    (chosen, highlight): (Selection, Selection),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    let (row, level) = lit(div().id(id.clone()), id, highlight, screen, cx);
    Face::Ui
        .apply(row, cx)
        .flex()
        .items_center()
        .gap(theme::SPACE_12)
        .h(theme::ROW)
        .px(theme::SPACE_8)
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .text_color(label_ink(level, cx))
        .when(highlight.is_selected(), |row| {
            row.bg(fill(pal(cx), Fill::Selected))
        })
        .children(leading.map(|glyph| {
            div()
                .text_color(icon_ink_on(level, Ground::Solid, cx))
                .child(icon(glyph, theme::ICON))
        }))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .children(trail)
        .when(chosen.is_selected(), |row| {
            row.child(icon(IconName::Check, theme::ICON))
        })
}
