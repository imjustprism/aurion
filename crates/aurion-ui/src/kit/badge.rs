//! The badge: a short status or count beside a name, at most one per row.

use aurion_proto::Status;
use gpui_kit::{App, Div, ParentElement as _, Rgba, SharedString, Styled as _, div};

use crate::palette::pal;
use crate::theme::{self, Face};

/// What a badge says, which sets its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::VariantArray)]
pub(crate) enum Badge {
    /// A plain fact, such as an effect's name.
    Neutral,
    /// Something the user must do, such as entering LED counts.
    Warn,
    /// An id, such as a header's printed name, in mono.
    Code,
}

/// Returns the badge for a device in `status`, with its words, or `None` when it is ready.
pub(crate) const fn for_status(status: Status) -> Option<(Badge, &'static str)> {
    match status {
        Status::Ready => None,
        Status::NeedsSetup => Some((Badge::Warn, "Needs setup")),
        Status::Unsupported => Some((Badge::Neutral, "Not supported yet")),
        Status::Faulted(_) => Some((Badge::Warn, "Not driven")),
    }
}

/// Returns the fill and text colour of `badge`.
fn colours(badge: Badge, cx: &App) -> (Rgba, Rgba) {
    let palette = pal(cx);
    let washed = |colour: Rgba| Rgba { a: 0.14, ..colour };
    match badge {
        Badge::Neutral | Badge::Code => (palette.elevated, palette.text_2),
        Badge::Warn => (washed(palette.warn), palette.warn),
    }
}

/// Returns a `badge` saying `text`.
pub(crate) fn badge(badge: Badge, text: impl Into<SharedString>, cx: &App) -> Div {
    let (fill, ink) = colours(badge, cx);
    let face = match badge {
        Badge::Code => Face::Data,
        Badge::Neutral | Badge::Warn => Face::Badge,
    };
    face.apply(div(), cx)
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(theme::BADGE)
        .px(theme::SPACE_6)
        .rounded(theme::RADIUS_SMALL)
        .bg(fill)
        .text_color(ink)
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
