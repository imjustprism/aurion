//! The Profiles page: each saved profile as a row, and New profile.
//!
//! The one shown is on the control fill and marked active; a click shows another. Each row's
//! actions button opens the profiles' menu on it: saving the lights over it, renaming,
//! duplicating and deleting it.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};

use crate::app::Lights;
use crate::centre::{centred, head};
use crate::chooser::Ask;
use crate::icons::icon;
use crate::kit::button::{Height, Variant, button};
use crate::kit::icon_button::icon_button;
use crate::kit::ink::{Ground, IconState, icon_colour};
use crate::kit::menu::Anchor;
use crate::kit::tooltip::Tip;
use crate::palette::{Fill, fill, pal};
use crate::profiles::ProfileId;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// The width of the page's block.
const BLOCK: f32 = 520.;

/// What the active profile's row says at its right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// The lights are as the profile has them.
    Active,
    /// The profile is shown, and the lights were changed since.
    Changed,
}

impl Mark {
    /// Returns the mark of a profile: none unless it is the `shown` one, then whether the
    /// lights differ from it, as `differs` tells (asked only for the shown one).
    fn of(shown: Selection, differs: impl FnOnce() -> bool) -> Option<Self> {
        match shown {
            Selection::Unselected => None,
            Selection::Selected if differs() => Some(Self::Changed),
            Selection::Selected => Some(Self::Active),
        }
    }

    /// Returns the mark's words.
    const fn words(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Changed => "Active, changed since",
        }
    }
}

/// Returns the button that opens the profiles' menu on profile `id`, keyed by its row's
/// `index`.
fn row_actions(
    id: ProfileId,
    index: u64,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let open = screen.chooser.menu.is_some() && screen.chooser.of == Some(id);
    icon_button(
        ElementId::NamedInteger("profile-actions".into(), index),
        (IconName::Ellipsis, theme::ICON, Tip::new("Profile actions")),
        Selection::of(&open, &true),
        screen,
        cx,
    )
    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
        this.chooser.open(Anchor::of(event), Some(id));
        cx.stop_propagation();
        cx.notify();
    }))
}

/// Returns the row of profile `id` named `name`, marked as `mark` says while it is the one
/// shown, showing it when clicked, its actions button at its right.
fn profile_row(
    (id, name, mark): (ProfileId, String, Option<Mark>),
    index: u64,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let chosen = Selection::of(&mark.is_some(), &true);
    let tail = mark.map(|mark| {
        Face::Small
            .apply(div(), cx)
            .flex()
            .items_center()
            .gap(theme::SPACE_8)
            .child(
                div()
                    .text_color(icon_colour(pal(cx), Ground::Solid, IconState::Selected))
                    .child(icon(IconName::Check, theme::ICON)),
            )
            .child(mark.words())
    });
    div()
        .id(ElementId::NamedInteger("profile".into(), index))
        .flex()
        .items_center()
        .h(theme::TWO_LINE_ROW)
        .px(theme::SPACE_12)
        .mx(-theme::SPACE_12)
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .when(chosen.is_selected(), |row| {
            row.bg(fill(pal(cx), Fill::Control))
        })
        .hover(|style| style.bg(fill(pal(cx), Fill::Control)))
        .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
            this.pick_profile(id, win, cx);
        }))
        .child(
            Face::Strong
                .apply(div(), cx)
                .flex_1()
                .min_w_0()
                .truncate()
                .child(name),
        )
        .children(tail)
        .child(
            div()
                .ml(theme::SPACE_8)
                .child(row_actions(id, index, screen, cx)),
        )
        .into_any_element()
}

/// Returns the button that saves the lights as a new profile, its naming popover opening
/// under it.
fn new_profile(cx: &Context<'_, Lights>) -> impl IntoElement {
    button(
        "new-profile",
        "New profile",
        (Variant::Secondary, Height::Form),
        Some(IconName::Plus),
        cx,
    )
    .on_click(cx.listener(|this, event: &ClickEvent, win, cx| {
        this.chooser.from = Some(Anchor::of(event));
        this.start_naming(Ask::SaveAs, win, cx);
    }))
}

/// Returns the page's rows: every profile, the shown one marked.
fn rows(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let list = screen.model.read(cx);
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_4)
        .children(
            screen
                .shelf
                .iter()
                .zip(0_u64..)
                .map(|((id, profile), index)| {
                    let shown = Selection::of(&screen.shelf.active, &Some(id));
                    let mark = Mark::of(shown, || profile.differs(list));
                    profile_row((id, profile.name.clone(), mark), index, screen, cx)
                }),
        )
}

/// Returns the Profiles page.
pub(crate) fn page(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let empty = screen.shelf.iter().next().is_none();
    let sub = empty.then(|| "Save the lights as they are now to come back to them.".to_owned());
    let block = div()
        .flex()
        .flex_col()
        .w(px(BLOCK))
        .child(head("Profiles", sub, screen, cx))
        .child(div().mt(theme::SPACE_24).child(rows(screen, cx)))
        .child(div().flex().mt(theme::SPACE_24).child(new_profile(cx)));
    centred(block).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks what the shown profile's row says: active while the lights are as it has them,
    /// and that they changed since otherwise.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_shown_profile_says_whether_the_lights_changed() {
        assert_eq!(Mark::of(Selection::Unselected, || false), None);
        assert_eq!(Mark::of(Selection::Unselected, || true), None);
        assert_eq!(Mark::of(Selection::Selected, || false), Some(Mark::Active));
        assert_eq!(Mark::of(Selection::Selected, || true), Some(Mark::Changed));
        assert_eq!(Mark::Active.words(), "Active");
        assert_eq!(Mark::Changed.words(), "Active, changed since");
    }
}
