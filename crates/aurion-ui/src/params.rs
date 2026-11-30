//! The Lighting dock's parameter controls, rendered for any effect from its descriptors alone.
//!
//! A second colour gets a swatch row, each step parameter a slider with its value, and the
//! direction a segmented control. The main colour has the ring, in [`crate::right`].

use aurion_core::{
    Direction, EffectKind, EffectParams, ParamId, ParamRange, ParamSpec, ParamValue, RunAcross,
    VariantArray as _,
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ElementId, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};

use crate::app::Lights;
use crate::kit::segmented::{choices, segmented};
use crate::kit::select::{labelled, wired};
use crate::kit::slider::slider;
use crate::kit::swatch::swatch;
use crate::lighting::LEVELS;
use crate::model::Shared;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// The width of a parameter row's label, so the controls after it line up.
const LABEL_WIDTH: f32 = 64.;
/// The width of a step slider's value, two mono digits.
const VALUE_WIDTH: f32 = 20.;

/// Returns one parameter row: `label` in its column, then `control` taking the rest.
fn row(label: &'static str, control: impl IntoElement, cx: &Context<'_, Lights>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_8)
        .min_h(theme::FIELD)
        .child(
            Face::Small
                .apply(div(), cx)
                .flex_shrink_0()
                .w(px(LABEL_WIDTH))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(control))
}

/// Returns the swatches that set the second colour, under its label from `spec`.
pub(crate) fn second_colour(
    (screen, spec, params): (&Lights, &ParamSpec, &EffectParams),
    cx: &Context<'_, Lights>,
) -> Div {
    let swatches = theme::led_presets()
        .into_iter()
        .zip(&screen.focus.swatches2)
        .zip(0_u64..)
        .map(|(((name, colour), focus), index)| {
            let chosen = Selection::of(&params.colour2, &colour);
            let id = ElementId::NamedInteger("second-colour".into(), index);
            swatch((id, name, colour), focus, chosen, cx).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.set_param(ParamId::Colour2, ParamValue::Colour(colour), cx);
                },
            ))
        });
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_6)
        .child(Face::Small.apply(div(), cx).child(spec.label))
        .child(
            div()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(theme::SPACE_2)
                .children(swatches),
        )
}

/// Returns the slider row of step parameter `spec`, showing its value at the right.
fn steps(
    (screen, spec, value): (&Lights, &ParamSpec, u8),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Option<Div> {
    let at = LEVELS.iter().position(|id| *id == spec.id)?;
    let state = screen.levels.get(at)?;
    let focus = screen.focus.levels.get(at)?;
    let control = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_8)
        .child(div().flex_1().child(slider(
            (state, focus),
            spec.label,
            screen.accent,
            window,
            cx,
        )))
        .child(
            Face::Data
                .apply(div(), cx)
                .w(px(VALUE_WIDTH))
                .text_color(pal(cx).text)
                .text_right()
                .child(SharedString::from(value.to_string())),
        );
    Some(row(spec.label, control, cx))
}

/// Returns the directions a select offers while the effect runs as `run` says: every one
/// across the whole layout, only the ways along a run otherwise.
fn directions(run: Shared<RunAcross>) -> Vec<Direction> {
    let across = run == Shared::Same(RunAcross::WholeLayout);
    Direction::VARIANTS
        .iter()
        .copied()
        .filter(|direction| across || direction.along_device() == *direction)
        .collect()
}

/// Returns the select row that sets the direction, labelled as `spec` says.
///
/// It offers every direction across the whole layout, and only Forward and Reverse along each
/// device, where `chosen` shows as the way along a run it gives.
fn direction(
    spec: &ParamSpec,
    chosen: Direction,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Div {
    let run = screen.shown(cx).run;
    let offered = directions(run);
    let shown = if offered.contains(&chosen) {
        chosen
    } else {
        chosen.along_device()
    };
    let options = offered
        .into_iter()
        .map(|direction| (direction.name(), direction))
        .collect();
    let wiring = wired(
        |this| &mut this.selects.direction,
        |this, direction, _, app| {
            this.set_param(ParamId::Direction, ParamValue::Direction(direction), app);
        },
    );
    let control = labelled(
        "direction",
        (options, Some(shown)),
        (&screen.selects.direction, wiring),
        screen,
        cx,
    );
    row(spec.label, control, cx)
}

/// Returns the segmented row that runs the effect along each device or across the whole
/// layout, with `chosen` raised; nothing is raised while the devices differ.
fn run_across(chosen: Shared<RunAcross>, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let options: Vec<(&'static str, Shared<RunAcross>)> = choices(RunAcross::name)
        .into_iter()
        .map(|(name, run)| (name, Shared::Same(run)))
        .collect();
    let control = segmented(
        "run-across",
        &options,
        chosen,
        |this, run, _, cx| {
            if let Shared::Same(run) = run {
                this.set_run(run, cx);
            }
        },
        (screen, cx),
    );
    row("Run across", control, cx)
}

/// Returns the option rows of `effect` with `params`: every step and direction parameter it
/// declares, in its order, then what it runs across when where an LED sits changes it; `None`
/// when it has none.
pub(crate) fn options(
    (screen, effect, params): (&Lights, EffectKind, &EffectParams),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Option<AnyElement> {
    let mut rows: Vec<Div> = effect
        .params()
        .iter()
        .filter_map(|spec| match (spec.id.range(), params.get(spec.id)) {
            (ParamRange::Steps { .. }, value) => {
                let step = crate::lighting::step_of(value)?;
                steps((screen, spec, step), window, cx)
            }
            (ParamRange::Direction, ParamValue::Direction(chosen)) => {
                Some(direction(spec, chosen, screen, cx))
            }
            (ParamRange::Colour | ParamRange::Direction, _) => None,
        })
        .collect();
    if effect.spatial() {
        rows.push(run_across(screen.shown(cx).run, screen, cx));
    }
    (!rows.is_empty()).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_6)
            .children(rows)
            .into_any_element()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the directions offered: all six across the whole layout, Forward and Reverse
    /// along each device or while the devices differ.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn directions_follow_what_the_effect_runs_across() {
        assert_eq!(directions(Shared::Same(RunAcross::WholeLayout)).len(), 6);
        let along = [Direction::Forward, Direction::Backward];
        assert_eq!(directions(Shared::Same(RunAcross::EachDevice)), along);
        assert_eq!(directions(Shared::Mixed), along);
    }
}
