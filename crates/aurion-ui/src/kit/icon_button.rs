//! The icon button: a 24 px ghost button holding one icon, which cannot be built without the
//! tooltip that names it.

use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, ElementId, InteractiveElement as _, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _,
};

use crate::app::Lights;
use crate::icons::icon;
use crate::kit::ink::{icon_ink, lit};
use crate::kit::tooltip::{Show, Tip};
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme;

/// Returns an icon button showing `glyph` at `size`, named by `tip` in its tooltip (unless the
/// tip is hidden), bright
/// when `state` says it is on and fading bright under the pointer; the caller adds what it
/// does.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    (glyph, size, tip): (IconName, Pixels, Tip),
    state: Selection,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Button {
    let id = id.into();
    let (button, level) = lit(Button::new(id.clone()), &id, state, screen, cx);
    let show = tip.shown();
    button
        .accessibility_label(tip.text())
        .when(show == Show::Always, |button| button.tooltip(tip.build()))
        .flex_shrink_0()
        .size(theme::COMPACT)
        .rounded(theme::RADIUS)
        .border(theme::HAIRLINE)
        .border_color(gpui_kit::transparent_black())
        .text_color(icon_ink(level, cx))
        .cursor_pointer()
        .hover(|style| style.bg(pal(cx).elevated))
        .active(|style| style.bg(pal(cx).selected))
        .focus_visible(|style| style.border_color(pal(cx).border_strong))
        .child(icon(glyph, size))
}
