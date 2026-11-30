//! The tooltip: a short text on the panel fill with a hairline, and an optional shortcut.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyView, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div,
};

use crate::kit::kbd::kbd;
use crate::palette::pal;
use crate::theme::{self, Face};

/// What a tooltip says: its text and, when the action has one, its shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tip {
    /// The text.
    text: SharedString,
    /// The keys that do the same, such as `Ctrl+B`.
    keys: Option<&'static str>,
}

impl Tip {
    /// Returns a tooltip saying `text`.
    pub(crate) fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            keys: None,
        }
    }

    /// Returns this tooltip with the shortcut `keys`, when there is one, after its text.
    #[must_use]
    pub(crate) const fn keys(mut self, keys: Option<&'static str>) -> Self {
        self.keys = keys;
        self
    }

    /// Returns the text, which also names the control it is on.
    pub(crate) fn text(&self) -> SharedString {
        self.text.clone()
    }

    /// Returns the builder GPUI calls to show the tooltip.
    pub(crate) fn build(self) -> impl Fn(&mut Window, &mut App) -> AnyView {
        move |window, cx| {
            let (text, keys) = (self.text.clone(), self.keys);
            let tooltip = Tooltip::element(move |_, app| {
                Face::Small
                    .apply(div(), app)
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_6)
                    .text_color(pal(app).text)
                    .child(text.clone())
                    .children(keys.map(|keys| kbd(keys, app)))
                    .into_any_element()
            });
            tooltip
                .bg(pal(cx).panel)
                .border_color(pal(cx).border)
                .rounded(theme::RADIUS)
                .shadow_none()
                .build(window, cx)
        }
    }
}
