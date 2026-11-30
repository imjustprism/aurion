//! The Lighting dock's parameter controls, rendered for any effect from its descriptors alone.
//!
//! A second colour gets a swatch row, each step parameter a slider with its value, and the
//! direction a segmented control. The main colour has the ring, in [`crate::right`].

use aurion_core::{
    Direction, EffectKind, EffectParams, Param, ParamSpec, RunAcross, VariantArray as _,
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
use crate::model::Shared;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// The width of a parameter row's label, so the controls after it line up, as K6 draws it.
const LABEL_WIDTH: f32 = 84.;
/// The width of a slider's value: room for `100 %` and `Mixed` in tabular figures, so every
/// slider in the dock ends on one edge.
const VALUE_WIDTH: f32 = 44.;

/// Returns one parameter row: `label` in its column, then `control` taking the rest.
pub(crate) fn row(label: &'static str, control: impl IntoElement, cx: &Context<'_, Lights>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_12)
        .min_h(theme::FIELD)
        .child(label_cell(label, cx))
        .child(div().flex_1().min_w_0().child(control))
}

/// Returns a parameter's label in its column: the second text colour, sentence case.
fn label_cell(label: &'static str, cx: &Context<'_, Lights>) -> Div {
    Face::Ui
        .apply(div(), cx)
        .flex_shrink_0()
        .w(px(LABEL_WIDTH))
        .text_color(pal(cx).text_2)
        .child(label)
}

/// Returns the swatches that set a colour other than the main one, under its label from
/// `spec`; `None` when the screen has no swatch row for it.
pub(crate) fn colour_row(
    (screen, spec, params): (&Lights, &ParamSpec, &EffectParams),
    cx: &Context<'_, Lights>,
) -> Option<Div> {
    let id = spec.id();
    let (_, handles) = screen
        .focus
        .colour_rows
        .iter()
        .find(|(row, _)| *row == id)?;
    let current = params.get(id).colour()?;
    let key: &'static str = id.into();
    let swatches = theme::led_presets()
        .into_iter()
        .zip(handles)
        .zip(0_u64..)
        .filter_map(|(((name, colour), focus), index)| {
            let param = Param::of_colour(id, colour)?;
            let chosen = Selection::of(&current, &colour);
            let element = ElementId::NamedInteger(key.into(), index);
            Some(swatch((element, name, colour), focus, chosen, cx).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.set_param(param, cx)),
            ))
        });
    let row = div()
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
        );
    Some(row)
}

/// Returns a slider row: `label` in its column, then `slider`, then `value` right-aligned in
/// its own column, so the label, slider ends and values of every slider row line up.
pub(crate) fn slider_row(
    label: &'static str,
    slider: impl IntoElement,
    value: SharedString,
    cx: &Context<'_, Lights>,
) -> Div {
    let control = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_12)
        .child(div().flex_1().child(slider))
        .child(
            Face::Data
                .apply(div(), cx)
                .flex_shrink_0()
                .w(px(VALUE_WIDTH))
                .text_color(pal(cx).text)
                .text_right()
                .child(value),
        );
    row(label, control, cx)
}

/// Returns the slider row of step parameter `spec`, showing its value at the right.
fn steps(
    (screen, spec, value): (&Lights, &ParamSpec, u8),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Option<Div> {
    let found = screen.steps.iter().find(|step| step.id == spec.id())?;
    let control = slider(
        (&found.state, &found.focus),
        spec.label,
        screen.accent,
        window,
        cx,
    );
    Some(slider_row(
        spec.label,
        control,
        value.to_string().into(),
        cx,
    ))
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
            this.set_param(Param::Direction(direction), app);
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
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .child(
            div()
                .flex()
                .items_center()
                .min_h(theme::FIELD)
                .child(label_cell("Run across", cx)),
        )
        .child(control)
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
        .filter_map(|spec| match params.get(spec.id()) {
            Param::Speed(_) | Param::Size(_) | Param::Density(_) => {
                let step = params.get(spec.id()).step()?;
                steps((screen, spec, step), window, cx)
            }
            Param::Direction(chosen) => Some(direction(spec, chosen, screen, cx)),
            Param::Colour(_) | Param::Colour2(_) => None,
        })
        .collect();
    if effect.spatial() {
        rows.push(run_across(screen.shown(cx).run, screen, cx));
    }
    (!rows.is_empty()).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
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
