//! The badge: a short status or count beside a name, at most one per row.

use aurion_proto::Status;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, Div, ParentElement as _, Rgba, SharedString, Styled as _, div};

use crate::palette::pal;
use crate::theme::{self, Face};

/// What a badge says, which sets its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Badge {
    /// A plain fact, such as an effect's name.
    Neutral,
    /// Something the user must do, such as entering LED counts.
    Warn,
    /// Something that failed.
    Danger,
    /// Something worth knowing that needs nothing done.
    Info,
    /// A number, in mono digits.
    Count,
}

/// Whether a badge leads with a dot in its text colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dot {
    /// A 6 px dot before the text.
    Shown,
    /// No dot.
    Hidden,
}

/// Returns the badge for a device in `status`, with its words, or `None` when it is ready.
pub(crate) const fn for_status(status: Status) -> Option<(Badge, &'static str)> {
    match status {
        Status::Ready => None,
        Status::NeedsSetup => Some((Badge::Warn, "Needs setup")),
        Status::Unsupported => Some((Badge::Neutral, "Not supported yet")),
    }
}

/// Returns the fill and text colour of `badge`.
fn colours(badge: Badge, cx: &App) -> (Rgba, Rgba) {
    let palette = pal(cx);
    let washed = |colour: Rgba| Rgba { a: 0.14, ..colour };
    match badge {
        Badge::Neutral | Badge::Count => (palette.elevated, palette.text_2),
        Badge::Warn => (washed(palette.warn), palette.warn),
        Badge::Danger => (washed(palette.red), palette.red),
        Badge::Info => (palette.selected, palette.text),
    }
}

/// Returns a `badge` saying `text`, led by a dot when `dot` says so.
pub(crate) fn badge(badge: Badge, text: impl Into<SharedString>, dot: Dot, cx: &App) -> Div {
    let (fill, ink) = colours(badge, cx);
    let face = match badge {
        Badge::Count => Face::Key,
        Badge::Neutral | Badge::Warn | Badge::Danger | Badge::Info => Face::Badge,
    };
    face.apply(div(), cx)
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::SPACE_4)
        .h(theme::BADGE)
        .px(theme::SPACE_6)
        .rounded(theme::RADIUS_SMALL)
        .bg(fill)
        .text_color(ink)
        .when(dot == Dot::Shown, |tag| {
            tag.child(div().size(theme::DOT).rounded_full().bg(ink))
        })
        .child(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that every status maps to its badge: none when ready.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn statuses_map_to_badges() {
        assert_eq!(for_status(Status::Ready), None);
        assert_eq!(
            for_status(Status::NeedsSetup),
            Some((Badge::Warn, "Needs setup"))
        );
        assert_eq!(
            for_status(Status::Unsupported),
            Some((Badge::Neutral, "Not supported yet"))
        );
    }
}
