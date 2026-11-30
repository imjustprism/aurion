//! The icon button: a 24 px ghost button holding one icon, which cannot be built without the
//! tooltip that names it; and the same button for an action of the action table.

use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::{
    ClickEvent, Context, ElementId, InteractiveElement as _, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _,
};

use crate::actions::Action;
use crate::app::Lights;
use crate::icons::icon;
use crate::kit::ink::{icon_ink, lit};
use crate::kit::tooltip::Tip;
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
    let named = button.accessibility_label(tip.text());
    tip.when_shown(named, |control, tip| control.tooltip(tip.build()))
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

/// Returns an icon button for `action`: its icon, its words and shortcut from the action table
/// in its tooltip, bright when `state` says it is on, running the action when clicked.
pub(crate) fn action_button(
    id: impl Into<ElementId>,
    action: Action,
    state: Selection,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Button {
    let tip = Tip::new(action.label(screen, cx).unwrap_or_default()).keys(action.shortcut());
    icon_button(id, (action.icon(), theme::ICON, tip), state, screen, cx)
        .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| action.run(this, win, cx)))
}
