//! The shared state colours: how bright a control is this frame, and the icon and label
//! colours at that brightness.

use gpui_kit::{App, Context, ElementId, Rgba, StatefulInteractiveElement};

use crate::app::Lights;
use crate::fade::{self, End};
use crate::palette::pal;
use crate::selection::Selection;
use crate::settings::Redraw;

/// Returns `element` telling the fade of `key` when the pointer is over it, and how bright it
/// is this frame, from 0 to 1: bright while hovered or `chosen`.
pub(crate) fn lit<E: StatefulInteractiveElement>(
    element: E,
    key: &ElementId,
    chosen: Selection,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> (E, f32) {
    let level = screen.fades.level(key, End::from(chosen), screen.clock);
    let owned = key.clone();
    let element = element.on_hover(cx.listener(move |this, over: &bool, window, cx| {
        let over = if *over { End::High } else { End::Low };
        this.fades.hover(&owned, over);
        match this.settings.redraw(window.window_handle().window_id()) {
            Redraw::App => cx.notify(),
            Redraw::Window => window.refresh(),
        }
    }));
    (element, level)
}

/// Returns the colour of an icon `level` of the way from dim to bright: the label's, so an
/// icon never reads fainter than the words beside it.
pub(crate) fn icon_ink(level: f32, cx: &App) -> Rgba {
    label_ink(level, cx)
}

/// Returns the colour of a label `level` of the way from dim to bright.
pub(crate) fn label_ink(level: f32, cx: &App) -> Rgba {
    fade::mix(pal(cx).text_2, pal(cx).text, level)
}
