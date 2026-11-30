//! The slider: a 4 px track filled in the accent up to a 12 px thumb that grows while it is
//! dragged.

use aurion_core::Rgb8;
use gpui_kit::base::slider::SliderState;
use gpui_kit::base::{Slider, SliderIndicator, SliderThumb, SliderTrack};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Entity, FocusHandle, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, relative,
};

use crate::colour;
use crate::palette::pal;
use crate::theme;

/// The slider's track height.
const TRACK_HEIGHT: Pixels = px(4.);
/// The slider's thumb, a light circle.
const THUMB: Pixels = px(12.);
/// The slider's thumb while it is dragged.
const THUMB_PRESSED: Pixels = px(14.);

/// Returns the slider `label` over `state`, focused through `focus`: a 4 px track filled in the
/// accent up to a light 12 px thumb that grows while it is dragged.
pub(crate) fn slider(
    (state, focus): (&Entity<SliderState>, &FocusHandle),
    label: &'static str,
    accent: Rgb8,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let slider = state.read(cx);
    let span = (slider.max_value() - slider.min_value()).max(f32::EPSILON);
    let share = ((slider.value().end() - slider.min_value()) / span).clamp(0., 1.);
    let ring = focus.is_focused(window) && window.last_input_was_keyboard();
    let fill = div().absolute().left_0().h_full().w(relative(share));
    let thumb = SliderThumb::new(state)
        .absolute()
        .top((TRACK_HEIGHT - THUMB) / 2.)
        .left(relative(share))
        .ml(-(THUMB / 2.))
        .size(THUMB)
        .rounded_full()
        .bg(pal(cx).text)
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
                .child(
                    SliderIndicator::new(state)
                        .relative()
                        .w_full()
                        .h(TRACK_HEIGHT)
                        .rounded_full()
                        .bg(pal(cx).field)
                        .child(fill.rounded_full().bg(colour::to_hsla(accent)))
                        .child(thumb),
                ),
        )
}
