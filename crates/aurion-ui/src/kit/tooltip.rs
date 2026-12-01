//! The tooltip: a short text on the panel fill with a hairline, and an optional shortcut.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyView, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div,
};

use crate::kit::kbd::kbd;
use crate::palette::pal;
use crate::theme::{self, Face};

/// Whether a control's tooltip shows under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Show {
    /// It shows.
    Always,
    /// It does not: something the control opened sits where it would.
    Hidden,
}

/// What a tooltip says: its text and, when the action has one, its shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tip {
    /// The text.
    text: SharedString,
    /// The keys that do the same, such as `Ctrl+B`.
    keys: Option<&'static str>,
    /// Whether it shows.
    show: Show,
}

impl Tip {
    /// Returns a tooltip saying `text`.
    pub(crate) fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            keys: None,
            show: Show::Always,
        }
    }

    /// Returns this tooltip showing as `show` says; the text still names the control.
    #[must_use]
    pub(crate) const fn show(mut self, show: Show) -> Self {
        self.show = show;
        self
    }

    /// Returns `target` with this tooltip given to it by `attach` while it shows, or as it is
    /// while it is hidden; the one way a control takes a tooltip that can hide.
    pub(crate) fn when_shown<T>(self, target: T, attach: impl FnOnce(T, Self) -> T) -> T {
        match self.show {
            Show::Always => attach(target, self),
            Show::Hidden => target,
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
                    .gap(theme::SPACE_8)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a tooltip is given only while it shows: a shown one is attached, a hidden
    /// one leaves the control as it was.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_hidden_tooltip_is_not_attached() {
        let attach = |count: u8, _: Tip| count + 1;
        assert_eq!(Tip::new("Shown").when_shown(0, attach), 1);
        assert_eq!(
            Tip::new("Hidden").show(Show::Hidden).when_shown(0, attach),
            0
        );
    }
}
