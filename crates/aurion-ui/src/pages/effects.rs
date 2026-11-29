//! The effects pages: the list of every effect, and one effect's tab.
//!
//! The list shows each effect with a live strip, what it looks like and how many options it
//! takes; an effect's tab draws it live on a fan and a strip with a way to set it on every
//! device that is set up. Every colour comes from `aurion-engine`.

use std::time::Instant;

use aurion_core::{EffectKind, Lighting, Rgb8, VariantArray as _};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, canvas, div, point, px,
};

use crate::{
    app::Lights,
    kit::badge::{Badge, Dot, badge},
    kit::button::{Height, Variant, button},
    kit::ink::{label_ink, lit},
    leds::{self, Shown},
    lists::{effect_index, preview_lighting},
    model::{self, Shared},
    palette::pal,
    render,
    selection::Selection,
    theme::{self, Face},
    workspace::Doc,
};

/// The colour the previews use when the devices share none.
const PREVIEW_COLOUR: Rgb8 = Rgb8::new(255, 122, 26);
/// The preview fan's size.
const FAN: f32 = 160.;
/// The LEDs on the preview fan's inner and outer rings, and on its strip.
const RINGS: (usize, usize, usize) = (8, 12, 24);
/// The preview's height.
const PREVIEW_HEIGHT: f32 = 220.;
/// The preview's width.
const PREVIEW_WIDTH: f32 = 520.;
/// The LEDs on each strip of the effects list.
const LIST_LEDS: usize = 20;
/// The width of each strip of the effects list: [`LIST_LEDS`] dots at the strip pitch.
const LIST_STRIP: f32 = 196.;
/// The height of each row of the effects list: a name line and a hint line.
const LIST_ROW: f32 = 48.;

/// Returns the colour previews show: the one the ready devices share, or [`PREVIEW_COLOUR`].
fn preview_colour(screen: &Lights, cx: &App) -> Rgb8 {
    match model::together(screen.model.read(cx)).colour {
        Shared::Same(colour) => colour,
        Shared::None | Shared::Mixed => PREVIEW_COLOUR,
    }
}

/// Returns the time since `epoch` in the engine's milliseconds, read from GPUI's clock.
fn since(epoch: Instant, cx: &App) -> aurion_core::Millis {
    render::millis(
        cx.background_executor()
            .now()
            .saturating_duration_since(epoch),
    )
}

/// Returns the live preview of `lighting` on one fan and one strip, timed from `epoch`.
fn preview(lighting: Lighting, epoch: Instant) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let at = since(epoch, cx);
            let mut inner = [Rgb8::BLACK; RINGS.0];
            let mut outer = [Rgb8::BLACK; RINGS.1];
            let mut strip = [Rgb8::BLACK; RINGS.2];
            render::preview(&mut inner, &lighting, at, 0);
            render::preview(&mut outer, &lighting, at, 8);
            render::preview(&mut strip, &lighting, at, 20);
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

/// Returns a live strip of [`LIST_LEDS`] showing `lighting`, timed from `epoch`.
fn strip(lighting: Lighting, epoch: Instant) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let mut leds = [Rgb8::BLACK; LIST_LEDS];
            render::preview(&mut leds, &lighting, since(epoch, cx), 0);
            let at = point(bounds.origin.x, bounds.center().y);
            leds::paint_strip(&leds, at, LIST_STRIP, Shown::Lit, window);
        },
    )
    .flex_shrink_0()
    .w(px(LIST_STRIP))
    .h(px(leds::STRIP_DOT))
}

/// Returns how many options `effect` takes, as a badge's words.
fn options(effect: EffectKind) -> String {
    model::counted(effect.params().len(), "option", "options")
}

/// Returns the Effects page: one row per effect with its live strip, name, what it looks like
/// and how many options it takes; clicking a row opens the effect's tab.
pub(crate) fn list(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let colour = preview_colour(screen, cx);
    let rows = EffectKind::VARIANTS.iter().map(|&effect| {
        let key = ElementId::NamedInteger("effects-page".into(), effect_index(effect));
        let (row, level) = lit(
            div().id(key.clone()),
            &key,
            Selection::Unselected,
            screen,
            cx,
        );
        row.flex()
            .items_center()
            .gap(theme::SPACE_24)
            .h(px(LIST_ROW))
            .px(theme::SPACE_12)
            .rounded(theme::RADIUS)
            .cursor_pointer()
            .hover(|style| style.bg(pal(cx).elevated))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.open_doc(Doc::Effect(effect), cx);
            }))
            .child(strip(preview_lighting(effect, colour), screen.epoch))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Face::Ui
                            .apply(div(), cx)
                            .text_color(label_ink(level, cx))
                            .child(effect.name()),
                    )
                    .child(Face::Small.apply(div(), cx).truncate().child(effect.hint())),
            )
            .child(badge(Badge::Count, options(effect), Dot::Hidden, cx))
    });
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .p(theme::SPACE_12)
        .children(rows)
        .into_any_element()
}

/// Returns the tab of `effect`.
pub(crate) fn doc(screen: &Lights, effect: EffectKind, cx: &Context<'_, Lights>) -> AnyElement {
    let users = model::driven(screen.model.read(cx))
        .filter(|lighting| lighting.effect == effect)
        .count();
    let use_line = match users {
        0 => "Not in use".to_owned(),
        count => format!("On {}", model::counted(count, "device", "devices")),
    };
    let lighting = preview_lighting(effect, preview_colour(screen, cx));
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
        .child(Face::Small.apply(div(), cx).child(effect.hint()))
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
