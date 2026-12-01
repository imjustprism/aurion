//! The slider: a 4 px track filled in the text colour up to a 14 px thumb that grows while it
//! is dragged; or, for a value the device cannot change, the same drawing quiet and inert.

use gpui_kit::base::slider::SliderState;
use gpui_kit::base::{Slider, SliderIndicator, SliderThumb, SliderTrack};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Entity, FocusHandle, IntoElement, ParentElement, Pixels, Rgba,
    StatefulInteractiveElement as _, Styled, Window, div, px, relative,
};

use crate::palette::{Fill, fill, pal};
use crate::theme;

/// The slider's track height.
const TRACK_HEIGHT: Pixels = px(4.);
/// The slider's thumb, a light circle.
const THUMB: Pixels = px(14.);
/// The slider's thumb while it is dragged.
const THUMB_PRESSED: Pixels = px(16.);

/// Whether the slider's value can be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slide {
    /// It can: the thumb follows the pointer and the arrows.
    Free,
    /// It cannot, on this device: drawn in the third text colour, taking no input.
    Fixed,
}

/// Returns `track`, 4 px tall on the track fill, filled in `ink` up to `share` of its width.
fn filled<E: Styled + ParentElement>(track: E, share: f32, ink: Rgba, cx: &App) -> E {
    track
        .w_full()
        .h(TRACK_HEIGHT)
        .rounded_full()
        .bg(fill(pal(cx), Fill::Track))
        .child(
            div()
                .absolute()
                .left_0()
                .h_full()
                .w(relative(share))
                .rounded_full()
                .bg(ink),
        )
}

/// Returns `thumb` placed at `share` of the track, 14 px round in `ink`.
fn placed<E: Styled>(thumb: E, share: f32, ink: Rgba) -> E {
    thumb
        .absolute()
        .top((TRACK_HEIGHT - THUMB) / 2.)
        .left(relative(share))
        .ml(-(THUMB / 2.))
        .size(THUMB)
        .rounded_full()
        .bg(ink)
}

/// Returns the slider `label` over `state`, focused through `focus`: a 4 px track filled in
/// the text colour up to a 14 px thumb that grows while it is dragged; quiet and inert when
/// `slide` is [`Slide::Fixed`].
pub(crate) fn slider(
    (state, focus): (&Entity<SliderState>, &FocusHandle),
    label: &'static str,
    slide: Slide,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let slider = state.read(cx);
    let span = (slider.max_value() - slider.min_value()).max(f32::EPSILON);
    let share = ((slider.value().end() - slider.min_value()) / span).clamp(0., 1.);
    let ink = match slide {
        Slide::Free => pal(cx).text,
        Slide::Fixed => pal(cx).text_3,
    };
    if slide == Slide::Fixed {
        let track = filled(div().relative(), share, ink, cx).child(placed(div(), share, ink));
        return div()
            .flex()
            .items_center()
            .w_full()
            .h(THUMB_PRESSED)
            .child(track)
            .into_any_element();
    }
    let ring = focus.is_focused(window) && window.last_input_was_keyboard();
    let thumb = placed(SliderThumb::new(state), share, ink)
        .cursor_pointer()
        .active(|style| {
            style
                .size(THUMB_PRESSED)
                .top((TRACK_HEIGHT - THUMB_PRESSED) / 2.)
                .ml(-(THUMB_PRESSED / 2.))
        })
        .when(ring, |thumb| {
            thumb
                .border(theme::HAIRLINE)
                .border_color(pal(cx).border_strong)
        });
    let track = filled(SliderIndicator::new(state).relative(), share, ink, cx).child(thumb);
    Slider::new(state)
        .accessibility_label(label)
        .track_focus(focus)
        .w_full()
        .h(THUMB_PRESSED)
        .child(
            SliderTrack::new(state)
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .child(track),
        )
        .into_any_element()
}
