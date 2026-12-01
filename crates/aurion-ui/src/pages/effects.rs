//! The Effects page: the effect list, and beside it the chosen effect running live as a band,
//! its name and one line on it, what it can be set to, and where to use it.

use aurion_core::{EffectKind, Rgb8};
use aurion_engine::render;
use aurion_proto::Target;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, fill, point, px, size,
};

use crate::app::Lights;
use crate::centre::{self, head};
use crate::kit::button::{Height, Variant, button};
use crate::kit::select::{Wiring, select};
use crate::lists::{preview_colour, preview_lighting};
use crate::live;
use crate::model::{self, Shared};
use crate::pages::lights::{about, editor};
use crate::params::row;
use crate::theme::{self, Face};
use crate::workspace::Doc;
use crate::{colour, leds};

/// The Effects page's line under its title: blank, so its list starts where every other
/// page's does, as the board sets it.
const BLANK_LINE: &str = "\u{a0}";
/// How many LEDs the band of the chosen effect shows across its width.
const BAND_LEDS: usize = 40;

/// Returns the effect the page shows: the one asked for, else the one the ready devices share,
/// else the first.
fn shown(asked: Option<EffectKind>, shared: Shared<EffectKind>) -> EffectKind {
    asked.unwrap_or(match shared {
        Shared::Same(effect) => effect,
        Shared::None | Shared::Mixed => EffectKind::Solid,
    })
}

/// Returns `effect` running live as a band of [`BAND_LEDS`] cells across the column, in the
/// colour the ready devices share.
fn band(effect: EffectKind, screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    let colour = preview_colour(model::together(screen.model.read(cx)).colour);
    let lighting = preview_lighting(effect, colour);
    live::preview_slot(&screen.live, lighting, |lighting, at, bounds, window| {
        let mut cells = [Rgb8::BLACK; BAND_LEDS];
        render::preview(&mut cells, lighting, at, 0);
        let width = f32::from(bounds.size.width) / leds::count_f32(BAND_LEDS);
        let height = bounds.size.height;
        for (index, led) in cells.iter().enumerate() {
            let left = bounds.origin.x + px((width * leds::count_f32(index)).floor());
            let cell = gpui_kit::Bounds::new(
                point(left, bounds.origin.y),
                size(px(width.ceil() + 1.), height),
            );
            window.paint_quad(fill(cell, colour::to_hsla(leds::displayed(*led))));
        }
    })
    .w_full()
    .h(theme::BAR)
}

/// Returns what `effect` can be set to, in a few words: its parameters' names, or that it
/// takes none.
fn settings_words(effect: EffectKind) -> String {
    let mut words = String::new();
    for (index, spec) in effect.params().iter().enumerate() {
        if index == 0 {
            words.push_str(spec.label);
        } else {
            words.push_str(", ");
            words.push_str(&spec.label.to_lowercase());
        }
    }
    if words.is_empty() {
        "Nothing to set".to_owned()
    } else {
        words
    }
}

/// Returns where Apply can set an effect: every ready device, then each ready device.
fn targets(screen: &Lights, cx: &Context<'_, Lights>) -> Vec<(SharedString, Target)> {
    let ready: Vec<_> = screen
        .model
        .read(cx)
        .devices()
        .iter()
        .filter(|device| device.ready_lighting().is_some())
        .collect();
    let names = model::told_apart(
        ready
            .iter()
            .map(|device| model::friendly_name(device))
            .collect(),
    );
    let devices = names
        .into_iter()
        .zip(&ready)
        .map(|(name, device)| (name.into(), Target::Device(device.id())));
    std::iter::once(("All lights".into(), Target::AllDevices))
        .chain(devices)
        .collect()
}

/// Returns the "Use on" row: where to set the effect, and Apply.
fn use_on(effect: EffectKind, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let wiring = Wiring {
        state: |this| &mut this.selects.use_on,
        pick: |this, target, _, app| {
            this.use_on = target;
            app.notify();
        },
        trails: None,
        none: "All lights",
    };
    let choose = select(
        "use-on",
        (targets(screen, cx), Some(screen.use_on)),
        (&screen.selects.use_on, wiring),
        screen,
        cx,
    );
    let apply = button(
        "apply-effect",
        "Apply",
        (Variant::Primary, Height::Form),
        None,
        cx,
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
        this.apply_effect_on(effect, win, cx);
    }));
    row(
        "Use on",
        div().w_full().child(choose),
        Some(apply.into_any_element()),
        cx,
    )
}

/// Returns the Effects page with `asked` chosen, or the effect the lights share.
pub(crate) fn page(
    screen: &Lights,
    asked: Option<EffectKind>,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let effect = shown(asked, model::together(screen.model.read(cx)).effect);
    let detail = div()
        .flex()
        .flex_col()
        .child(
            div()
                .rounded(theme::RADIUS)
                .overflow_hidden()
                .child(band(effect, screen, cx)),
        )
        .child(div().mt(theme::SPACE_32).child(about(effect, cx)))
        .child(
            div()
                .mt(theme::SPACE_16)
                .child(row(
                    "Settings",
                    Face::Ui.apply(div(), cx).child(settings_words(effect)),
                    None,
                    cx,
                ))
                .child(use_on(effect, screen, cx)),
        );
    let (width, _) = centre::body(screen, window);
    editor(
        (
            head("Effects", Some(BLANK_LINE.to_owned()), screen, cx),
            (Some(effect), |this, picked, _, app| {
                this.open_doc(Doc::Effect(picked), app);
            }),
        ),
        detail,
        width,
        (screen, cx),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks which effect the page shows: the one asked for, else the shared one, else Solid.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_page_shows_the_effect_asked_for() {
        let rainbow = Shared::Same(EffectKind::Rainbow);
        assert_eq!(shown(Some(EffectKind::Wave), rainbow), EffectKind::Wave);
        assert_eq!(shown(None, rainbow), EffectKind::Rainbow);
        assert_eq!(shown(None, Shared::Mixed), EffectKind::Solid);
    }

    /// Checks the words for what an effect can be set to: Solid's one colour, Rainbow's
    /// parameters in order with the first capitalised.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn settings_are_named_in_a_few_words() {
        assert_eq!(settings_words(EffectKind::Solid), "Colour");
        assert_eq!(
            settings_words(EffectKind::Rainbow),
            "Speed, direction, spread"
        );
    }
}
