//! The content card beside the sidebar: one rounded card, solid in the theme's centre colour,
//! showing one page, and the title block every page starts with.

use gpui_kit::{
    AnyElement, App, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px, relative,
};

use crate::app::{Fps, Lights};
use crate::model;
use crate::palette::pal;
use crate::theme::{self, Face};
use crate::workspace::Doc;
use crate::{left, live, pages};

/// The room the frame rate takes, painted by the live layer while something moves: "999 fps".
const FPS_WIDTH: f32 = 56.;

/// Returns the one refusal a page says: the model's, over the profile chooser's.
fn refusal_line(model: Option<String>, chooser: Option<String>) -> Option<String> {
    model.or(chooser)
}

/// Returns the words of the last change the model or the profiles refused, while one is
/// unanswered.
pub(crate) fn refusal_words(screen: &Lights, cx: &App) -> Option<String> {
    let model = screen.refusal.map(|refusal| {
        let said = model::refusal(screen.model.read(cx), &refusal);
        format!("Not changed: {said}.")
    });
    let chooser = screen.chooser.failed.as_ref().map(ToString::to_string);
    refusal_line(model, chooser)
}

/// Returns the last change the model or the profiles refused, in red, while one is
/// unanswered: the user would not otherwise see that nothing changed.
fn refusal(screen: &Lights, cx: &Context<'_, Lights>) -> Option<Div> {
    refusal_words(screen, cx).map(|text| {
        Face::Small
            .apply(div(), cx)
            .mt(theme::SPACE_4)
            .text_color(pal(cx).red)
            .child(text)
    })
}

/// Returns a page's title block: `title` in the display face, the quiet `sub` line under it
/// when there is one, and under them the refusal waiting to be said.
pub(crate) fn head(
    title: impl Into<SharedString>,
    sub: Option<String>,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .child(Face::Display.apply(div(), cx).child(title.into()))
        .children(sub.map(|sub| {
            Face::Ui
                .apply(div(), cx)
                .mt(theme::SPACE_4)
                .text_color(pal(cx).text_2)
                .child(sub)
        }))
        .children(refusal(screen, cx))
}

/// Returns the left room between the sidebar and the card: the inset while the sidebar is
/// folded away, none while it shows, and between them as its fade says.
fn left_room(screen: &Lights) -> f32 {
    f32::from(theme::INSET) * (1. - screen.sidebar.open(screen.clock))
}

/// Returns the size of the card in `window`: the window less the titlebar, the sidebar and
/// the insets round the card.
pub(crate) fn body(screen: &Lights, window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    body_in(
        (f32::from(viewport.width), f32::from(viewport.height)),
        f32::from(left::width(screen)) + left_room(screen),
    )
}

/// Returns the size of the card in a window `viewport` wide and tall, with `left` taken at
/// its left by the sidebar or the inset: less the titlebar above it and the inset at its right
/// and bottom.
pub(crate) fn body_in((width, height): (f32, f32), left: f32) -> (f32, f32) {
    let inset = f32::from(theme::INSET);
    (
        width - left - inset,
        height - f32::from(theme::TITLEBAR) - inset,
    )
}

/// Returns the frame rate's slot, painted by the live layer, while `--fps` asks for it.
fn frame_rate(screen: &Lights, cx: &App) -> Option<Div> {
    match screen.fps {
        Fps::Shown => Some(
            div()
                .absolute()
                .top(theme::SPACE_12)
                .right(theme::SPACE_16)
                .child(
                    live::fps_slot(&screen.live)
                        .w(px(FPS_WIDTH))
                        .h(Face::Small.line()),
                ),
        )
        .map(|slot| slot.text_color(pal(cx).text_3)),
        Fps::Hidden => None,
    }
}

/// Returns the card: the page shown, scrolling when it is taller than the card, with the
/// frame rate at its top right when asked for. The layout canvas fills it on the stage colour.
pub(crate) fn card(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> impl IntoElement {
    let (page, ground): (AnyElement, _) = match screen.doc {
        Doc::Lights => (pages::lights::page(screen, window, cx), pal(cx).center),
        Doc::Effects => (
            pages::effects::page(screen, None, window, cx),
            pal(cx).center,
        ),
        Doc::Effect(effect) => (
            pages::effects::page(screen, Some(effect), window, cx),
            pal(cx).center,
        ),
        Doc::Profiles => (pages::profiles::page(screen, cx), pal(cx).center),
        Doc::Layout => (pages::layout::doc(screen, window, cx), pal(cx).stage),
    };
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .ml(px(left_room(screen)))
        .mr(theme::INSET)
        .mb(theme::INSET)
        .rounded(theme::RADIUS_CARD)
        .overflow_hidden()
        .bg(ground)
        .child(
            div()
                .id("card")
                .size_full()
                .overflow_y_scroll()
                .child(div().min_h(relative(1.)).flex().flex_col().child(page)),
        )
        .children(frame_rate(screen, cx))
}

/// Returns `block` centred in the card, with the design's room round it, so a short page sits
/// in the middle and a tall one scrolls from its top.
pub(crate) fn centred(block: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .p(theme::SPACE_48)
        .child(block)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a page says one refusal: the model's over the chooser's, either alone, or
    /// none.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn one_refusal_is_said() {
        let said = |text: &str| Some(text.to_owned());
        assert_eq!(refusal_line(said("model"), said("chooser")), said("model"));
        assert_eq!(refusal_line(None, said("chooser")), said("chooser"));
        assert_eq!(refusal_line(None, None), None);
    }

    /// Checks the card's size: the window less the 48 px titlebar, the sidebar's 240 px and
    /// the 8 px insets at the card's right and bottom; with the sidebar folded, the inset at
    /// its left too.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_card_is_the_window_less_the_chrome() {
        assert_eq!(body_in((1180., 760.), 240.), (932., 704.));
        assert_eq!(body_in((1040., 680.), 8.), (1024., 624.));
    }
}
