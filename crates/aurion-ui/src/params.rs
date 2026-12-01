//! An effect's control rows, rendered for any effect from its descriptors alone: each row its
//! label in a 112 px column, its control in a 244 px column and its value 16 px after it.
//!
//! The main colour gets the presets and the hex field, any other colour a row of presets, each
//! step parameter a slider with its value, the direction a select, and what the effect runs
//! across a segmented control; brightness has a row of its own.

use aurion_core::{
    Direction, EffectKind, EffectParams, Param, ParamSpec, Rgb8, RunAcross, VariantArray as _,
};
use aurion_proto::Brightness;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ElementId, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, SharedString, Styled as _, Window, div,
};

use crate::app::Lights;
use crate::kit::input::{Entry, Script, text_input};
use crate::kit::segmented::{choices, segmented};
use crate::kit::select::{labelled, wired};
use crate::kit::slider::slider;
use crate::kit::swatch::swatch;
use crate::model::Shared;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// What a preset does when chosen: sets a colour on the lights shown.
type Pick = fn(&mut Lights, Rgb8, &mut Window, &mut Context<'_, Lights>);

/// Returns one control row: `label` in its column, then `control` in its column, then `value`
/// when there is one.
pub(crate) fn row(
    label: &'static str,
    control: impl IntoElement,
    value: Option<AnyElement>,
    cx: &Context<'_, Lights>,
) -> Div {
    div()
        .flex()
        .items_center()
        .min_h(theme::PARAM_ROW)
        .child(
            Face::Ui
                .apply(div(), cx)
                .flex_shrink_0()
                .w(theme::LABEL_COLUMN)
                .text_color(pal(cx).text_2)
                .child(label),
        )
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .w(theme::CONTROL_COLUMN)
                .child(control),
        )
        .children(value.map(|value| div().ml(theme::SPACE_16).child(value)))
}

/// Returns a slider's value as its row shows it, in the value face.
fn value(words: SharedString, cx: &Context<'_, Lights>) -> AnyElement {
    Face::Data
        .apply(div(), cx)
        .whitespace_nowrap()
        .child(words)
        .into_any_element()
}

/// Returns the presets keyed `key` with `current` ringed, spread across the control column,
/// each focused through its handle in `handles` and running `pick` with its colour.
pub(crate) fn presets(
    (key, current, handles): (&'static str, Rgb8, &[FocusHandle; 9]),
    pick: Pick,
    cx: &Context<'_, Lights>,
) -> Div {
    let swatches = theme::led_presets()
        .into_iter()
        .zip(handles)
        .zip(0_u64..)
        .map(|(((name, colour), focus), index)| {
            let chosen = Selection::of(&current, &colour);
            let element = ElementId::NamedInteger(key.into(), index);
            swatch((element, name, colour), focus, chosen, cx).on_click(
                cx.listener(move |this, _: &ClickEvent, win, cx| pick(this, colour, win, cx)),
            )
        });
    div()
        .flex()
        .items_center()
        .justify_between()
        .w(theme::CONTROL_COLUMN)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, win, cx| {
            this.on_swatch_key(event, win, cx);
        }))
        .children(swatches)
}

/// Returns the hex field showing and setting the main colour.
pub(crate) fn hex_field(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> Div {
    div().child(text_input(
        (&screen.hex, screen.hex_entry, Script::Hex),
        theme::HEX_INPUT_WIDTH,
        window,
        cx,
    ))
}

/// Returns the line saying the hex field's last entry was not a colour, while it was refused.
pub(crate) fn hex_refusal(screen: &Lights, cx: &Context<'_, Lights>) -> Option<Div> {
    (screen.hex_entry == Entry::Refused).then(|| {
        Face::Small
            .apply(div(), cx)
            .text_color(pal(cx).red)
            .child("Six hex digits, such as #FF7A1A.")
    })
}

/// Returns the main colour's row: the presets across the control column and the hex field
/// after it, with the refusal of a bad entry under them.
pub(crate) fn colour_row(
    (screen, current): (&Lights, Rgb8),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Div {
    let presets = presets(
        ("colour", current, &screen.focus.swatches),
        Lights::apply_colour,
        cx,
    );
    let hex = hex_field(screen, window, cx).into_any_element();
    div()
        .flex()
        .flex_col()
        .child(row("Colour", presets, Some(hex), cx))
        .children(hex_refusal(screen, cx).map(|line| line.ml(theme::LABEL_COLUMN)))
}

/// Returns the presets row of a colour other than the main one, labelled as `spec` says;
/// `None` when the page has no swatches for it.
fn other_colour(
    (screen, spec, params): (&Lights, &ParamSpec, &EffectParams),
    cx: &Context<'_, Lights>,
) -> Option<Div> {
    let id = spec.id();
    let (_, handles) = screen
        .focus
        .colour_rows
        .iter()
        .find(|(row, _)| *row == id)?;
    let Param::Colour2(current) = params.get(id) else {
        return None;
    };
    let key: &'static str = id.into();
    let presets = presets((key, current, handles), Lights::set_second_colour, cx);
    Some(row(spec.label, presets, None, cx))
}

/// Returns the slider row of step parameter `spec`, its value after it.
fn steps(
    (screen, spec, step): (&Lights, &ParamSpec, u8),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Option<Div> {
    let found = screen.steps.iter().find(|each| each.id == spec.id())?;
    let control = slider((&found.state, &found.focus), spec.label, window, cx);
    let shown = value(step.to_string().into(), cx);
    Some(row(spec.label, control, Some(shown), cx))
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
/// device, `run` saying which the lights run across, where `chosen` shows as the way along a
/// run it gives.
fn direction(
    (spec, chosen, run): (&ParamSpec, Direction, Shared<RunAcross>),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Div {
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
    row(spec.label, div().w_full().child(control), None, cx)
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
    row("Run across", control.w_full(), None, cx)
}

/// Returns the rows of `effect` with `params` after its main colour: every other colour, step
/// and direction it declares, in its order, then what it runs across, `run`, when where an LED
/// sits changes it.
pub(crate) fn options(
    (screen, effect, params, run): (&Lights, EffectKind, &EffectParams, Shared<RunAcross>),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Vec<Div> {
    let mut rows: Vec<Div> = effect
        .params()
        .iter()
        .filter_map(|spec| match params.get(spec.id()) {
            Param::Speed(_) | Param::Size(_) | Param::Density(_) => {
                let step = params.get(spec.id()).step()?;
                steps((screen, spec, step), window, cx)
            }
            Param::Direction(chosen) => Some(direction((spec, chosen, run), screen, cx)),
            Param::Colour2(_) => other_colour((screen, spec, params), cx),
            Param::Colour(_) => None,
        })
        .collect();
    if effect.spatial() {
        rows.push(run_across(run, screen, cx));
    }
    rows
}

/// Returns a brightness as its row writes it: `80%`, as the design does.
pub(crate) fn percent_words(percent: u8) -> String {
    format!("{percent}%")
}

/// Returns the brightness the lights hold, as its row writes it.
pub(crate) fn brightness_words(shared: Shared<Brightness>) -> SharedString {
    match shared {
        Shared::Same(level) => percent_words(level.percent()).into(),
        Shared::Mixed => "Mixed".into(),
        Shared::None => "\u{2014}".into(),
    }
}

/// Returns the brightness row: its slider and its value as the lights hold it; "Mixed" while
/// the devices differ.
pub(crate) fn brightness(
    (screen, shared): (&Lights, Shared<Brightness>),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Div {
    let control = div()
        .w_full()
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, win, cx| {
            this.on_brightness_key(event, win, cx);
        }))
        .child(slider(
            (&screen.brightness, &screen.focus.brightness),
            "Brightness",
            window,
            cx,
        ));
    row(
        "Brightness",
        control,
        Some(value(brightness_words(shared), cx)),
        cx,
    )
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

    /// Checks a percentage as its row writes it: the number and the sign, no space, the rule
    /// the design document states and itself keeps.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn percentages_are_written_as_the_design_does() {
        assert_eq!(percent_words(100), "100%");
        assert_eq!(percent_words(7), "7%");
        let design = include_str!("../../../docs/design/ui.md");
        assert!(design.contains("A percentage is written with no space"));
        assert!(design.contains(r#""80%""#));
        let spaced = design
            .split(" %")
            .zip(design.split(" %").skip(1))
            .filter(|(before, _)| before.ends_with(|last: char| last.is_ascii_digit()))
            .count();
        assert_eq!(spaced, 0);
    }
}
