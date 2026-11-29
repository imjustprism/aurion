//! An effect's tab: the effect drawn live on a fan and a strip, what it looks like, how many
//! devices use it, and a way to set it on every device that is set up.

use std::time::Instant;

use aurion_core::Rgb8;
use aurion_proto::{Brightness, Effect, Lighting};
use gpui_kit::{
    AnyElement, ClickEvent, Context, IntoElement, ParentElement as _, Styled as _, canvas, div,
    point, px,
};

use crate::app::Lights;
use crate::kit::{
    badge::{Badge, Dot, badge},
    button::{Height, Variant, button},
};
use crate::leds::{self, Shown};
use crate::model::{self, Shared};
use crate::palette::pal;
use crate::sample_effects;
use crate::theme::{self, Face};

/// The colour the preview uses when the devices share none.
const PREVIEW_COLOUR: Rgb8 = Rgb8::new(255, 122, 26);
/// The preview fan's size.
const FAN: f32 = 160.;
/// The LEDs on the preview fan's inner and outer rings, and on its strip.
const RINGS: (usize, usize, usize) = (8, 12, 24);
/// The preview's height.
const PREVIEW_HEIGHT: f32 = 220.;
/// The preview's width.
const PREVIEW_WIDTH: f32 = 520.;

/// Returns the live preview of `lighting` on one fan and one strip, timed from `epoch`.
fn preview(lighting: Lighting, epoch: Instant) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let at = cx
                .background_executor()
                .now()
                .saturating_duration_since(epoch);
            let mut inner = [Rgb8::BLACK; RINGS.0];
            let mut outer = [Rgb8::BLACK; RINGS.1];
            let mut strip = [Rgb8::BLACK; RINGS.2];
            sample_effects::preview(&mut inner, lighting, at);
            sample_effects::preview(&mut outer, lighting, at);
            sample_effects::preview(&mut strip, lighting, at);
            let middle = f32::from(bounds.size.height) / 2.;
            let centre = bounds.origin + point(px(24. + FAN / 2.), px(middle));
            leds::paint_fan(centre, FAN, (&inner, &outer), Shown::Lit, window);
            let left = bounds.origin + point(px(FAN + 64.), px(middle));
            leds::paint_strip(&strip, left, PREVIEW_WIDTH - FAN - 88., Shown::Lit, window);
        },
    )
    .w(px(PREVIEW_WIDTH))
    .h(px(PREVIEW_HEIGHT))
}

/// Returns the tab of `effect`.
pub(crate) fn doc(screen: &Lights, effect: Effect, cx: &Context<'_, Lights>) -> AnyElement {
    let list = screen.model.read(cx);
    let colour = match model::together(list).colour {
        Shared::Same(colour) => colour,
        Shared::None | Shared::Mixed => PREVIEW_COLOUR,
    };
    let users = model::driven(list)
        .filter(|lighting| lighting.effect == effect)
        .count();
    let use_line = match users {
        0 => "Not in use".to_owned(),
        count => format!("On {}", model::counted(count, "device", "devices")),
    };
    let lighting = Lighting {
        effect,
        colour,
        brightness: Brightness::FULL,
    };
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::SPACE_12)
        .p(theme::SPACE_24)
        .child(
            div()
                .rounded(theme::RADIUS_POPOVER)
                .border(theme::HAIRLINE)
                .border_color(pal(cx).border)
                .bg(pal(cx).stage)
                .child(preview(lighting, screen.epoch)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_8)
                .child(Face::Title.apply(div(), cx).child(effect.name()))
                .child(badge(Badge::Neutral, use_line, Dot::Hidden, cx)),
        )
        .child(
            Face::Small
                .apply(div(), cx)
                .child(model::effect_hint(effect)),
        )
        .child(
            button(
                "apply-effect",
                "Apply to all devices",
                (Variant::Primary, Height::Compact),
                None,
                cx,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.apply_effect_to_all(effect, cx);
            })),
        )
        .into_any_element()
}
