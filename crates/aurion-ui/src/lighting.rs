//! The Lighting dock's state changes: what the selected row shows, and setting its effect,
//! parameters and brightness on the selection or on every device.

use aurion_core::{EffectKind, Param, ParamId, ParamRange, Rgb8, RunAcross, VariantArray as _};
use aurion_proto::{Brightness, Command, Device, DeviceList, Lighting, Target};
use gpui_kit::{App, Context, KeyDownEvent, Window};

use crate::app::{Lights, Press};
use crate::colour;
use crate::kit::input::Entry;
use crate::model::{Pick, Shared, Together, together};

/// Returns every parameter set with a slider, with its lowest and highest step, in
/// [`ParamId`] order; a new step parameter gets its slider from here.
pub(crate) fn step_params() -> impl Iterator<Item = (ParamId, u8, u8)> {
    ParamId::VARIANTS.iter().filter_map(|id| match id.range() {
        ParamRange::Steps { min, max } => Some((*id, min, max)),
        ParamRange::Colour | ParamRange::Direction => None,
    })
}

/// Returns every colour parameter, in [`ParamId`] order; a new one gets its swatches from here.
pub(crate) fn colour_params() -> impl Iterator<Item = ParamId> {
    ParamId::VARIANTS
        .iter()
        .copied()
        .filter(|id| matches!(id.range(), ParamRange::Colour))
}

/// Returns the brightness at slider value `value`: the largest whole percent not above it,
/// held to `0..=100`.
pub(crate) fn percent(value: f32) -> Brightness {
    let whole = (0..=100_u8)
        .rev()
        .find(|step| f32::from(*step) <= value)
        .unwrap_or(0);
    Brightness::new(whole).unwrap_or(Brightness::FULL)
}

/// Returns the step a slider at `value` gives parameter `id`: the largest whole step not above
/// it, held to the parameter's range; `None` for a parameter not set with a slider.
pub(crate) fn level(id: ParamId, value: f32) -> Option<Param> {
    let ParamRange::Steps { min, max } = id.range() else {
        return None;
    };
    let step = (min..=max)
        .rev()
        .find(|step| f32::from(*step) <= value)
        .unwrap_or(min);
    id.at_step(step).ok().flatten()
}

/// Returns the swatch the arrow `key` moves to from `at`, as (row, index), in a grid of
/// `(rows, count)`: Left and Right along the row, Up and Down between rows, stopping at the
/// edges; `None` for any other key.
pub(crate) fn swatch_step(
    (row, index): (usize, usize),
    key: &str,
    (rows, count): (usize, usize),
) -> Option<(usize, usize)> {
    let (last_row, last) = (rows.saturating_sub(1), count.saturating_sub(1));
    match key {
        "right" => Some((row, index.saturating_add(1).min(last))),
        "left" => Some((row, index.saturating_sub(1))),
        "down" => Some((row.saturating_add(1).min(last_row), index)),
        "up" => Some((row.saturating_sub(1), index)),
        _ => None,
    }
}

/// Returns the hue a drag over the colour ring sets: `hue` while a press that began on the
/// ring is held, none for a drag that began anywhere else, such as on a menu row above it.
pub(crate) const fn dragged_hue(ring: Press, hue: f32) -> Option<f32> {
    match ring {
        Press::Held => Some(hue),
        Press::Idle => None,
    }
}

/// Returns the lighting `pick` shows in `list`: what the ready devices share, or one device's
/// while it is ready to light; a device that is not shows none, though it keeps a lighting
/// for when it is.
pub(crate) fn shown_of(list: &DeviceList, pick: Pick) -> Together {
    match pick {
        Pick::All => together(list),
        Pick::Device(id) => {
            let lighting = list.get(id).and_then(Device::ready_lighting);
            let of = |found: Option<Lighting>| found.map_or(Shared::None, Shared::Same);
            Together {
                effect: of(lighting).map(|lit| lit.effect),
                params: of(lighting).map(|lit| lit.params),
                colour: of(lighting).map(|lit| lit.params.colour),
                brightness: of(lighting).map(|lit| lit.brightness),
                run: of(lighting).map(|lit| lit.run),
                mean: lighting.map(|lighting| lighting.brightness),
            }
        }
    }
}

/// Returns `target` while it still names lights in `list` that are ready, else every ready
/// device, so the Effects page never sends its effect to a device that left.
pub(crate) fn kept_target(target: Target, list: &DeviceList) -> Target {
    match target {
        Target::AllDevices => Target::AllDevices,
        Target::Device(id) => match list.get(id).and_then(Device::ready_lighting) {
            Some(_) => target,
            None => Target::AllDevices,
        },
    }
}

impl Lights {
    /// Returns where the lights page's changes go: every ready device on All lights, else
    /// the device the selected row picks.
    pub(crate) const fn target(&self) -> Target {
        match self.pick() {
            Pick::All => Target::AllDevices,
            Pick::Device(id) => Target::Device(id),
        }
    }

    /// Returns the lighting the selected row shows: one device's, or what the ready devices
    /// share.
    pub(crate) fn shown(&self, cx: &App) -> Together {
        shown_of(self.model.read(cx), self.pick())
    }

    /// Shows the selected row's brightness and steps on the sliders and its colour in the hex
    /// input.
    pub(crate) fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let shown = self.shown(cx);
        let level = f32::from(shown.mean.map_or(100, Brightness::percent));
        self.brightness
            .update(cx, |slider, cx| slider.set_value(level, window, cx));
        if let Shared::Same(params) = shown.params {
            for slider in &self.steps {
                let Some(step) = params.get(slider.id).step() else {
                    continue;
                };
                slider.state.update(cx, |slider, cx| {
                    slider.set_value(f32::from(step), window, cx);
                });
            }
        }
        let text = match shown.colour {
            Shared::Same(colour) => colour::to_hex(colour),
            Shared::None | Shared::Mixed => String::new(),
        };
        self.hex
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.hex_entry = Entry::Fine;
    }

    /// Applies the selected row's lighting `command` to [`Self::target`], recording a refusal
    /// for the page header.
    fn send(&mut self, command: &Command, cx: &mut Context<'_, Self>) {
        self.refusal = self.apply(command, cx).err();
    }

    /// Applies `effect` to the selected row, and shows its parameters on the controls.
    pub(crate) fn apply_effect(
        &mut self,
        effect: EffectKind,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let target = self.target();
        self.send(&Command::SetEffect { target, effect }, cx);
        self.sync_controls(window, cx);
    }

    /// Applies `effect` to the lights the Effects page's "Use on" names, and shows the
    /// selection's parameters on the controls.
    pub(crate) fn apply_effect_on(
        &mut self,
        effect: EffectKind,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let target = self.use_on;
        self.send(&Command::SetEffect { target, effect }, cx);
        self.sync_controls(window, cx);
    }

    /// Sets `param` on the selected row.
    pub(crate) fn set_param(&mut self, param: Param, cx: &mut Context<'_, Self>) {
        let target = self.target();
        self.send(&Command::SetParam { target, param }, cx);
    }

    /// Applies `colour` to the selected row and shows it in the hex input.
    pub(crate) fn apply_colour(
        &mut self,
        colour: Rgb8,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.set_param(Param::Colour(colour), cx);
        self.hex.update(cx, |input, cx| {
            input.set_value(colour::to_hex(colour), window, cx);
        });
        self.hex_entry = Entry::Fine;
    }

    /// Sets the second colour to `colour` on the selected row.
    pub(crate) fn set_second_colour(
        &mut self,
        colour: Rgb8,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.set_param(Param::Colour2(colour), cx);
    }

    /// Applies the fully saturated colour at `hue` turns around the wheel, red at 0.
    pub(crate) fn set_hue(&mut self, hue: f32, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.apply_colour(colour::from_hue(hue), window, cx);
    }

    /// Applies the colour at `hue` while a press that began on the colour ring is held.
    pub(crate) fn drag_hue(&mut self, hue: f32, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(hue) = dragged_hue(self.ring, hue) {
            self.set_hue(hue, window, cx);
        }
    }

    /// Runs the selected row's effect along each device or across the whole layout.
    pub(crate) fn set_run(&mut self, run: RunAcross, cx: &mut Context<'_, Self>) {
        let target = self.target();
        self.send(&Command::SetRunAcross { target, run }, cx);
    }

    /// Applies `level` to the selected row.
    pub(crate) fn set_brightness(&mut self, brightness: Brightness, cx: &mut Context<'_, Self>) {
        let target = self.target();
        self.send(&Command::SetBrightness { target, brightness }, cx);
    }

    /// Applies the colour typed in the hex input, or marks the entry when it is not one.
    pub(crate) fn commit_hex(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let text = self.hex.read(cx).value();
        if text.trim().is_empty() {
            self.hex_entry = Entry::Fine;
        } else if let Some(colour) = colour::from_hex(&text) {
            self.apply_colour(colour, window, cx);
        } else {
            self.hex_entry = Entry::Refused;
        }
        cx.notify();
    }

    /// Handles Shift with Left or Right on the slider: moves brightness by ten.
    pub(crate) fn on_brightness_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !event.keystroke.modifiers.shift {
            return;
        }
        let step = match event.keystroke.key.as_str() {
            "right" => 10.,
            "left" => -10.,
            _ => return,
        };
        let level = percent(self.brightness.read(cx).value().end() + step);
        self.brightness.update(cx, |slider, cx| {
            slider.set_value(f32::from(level.percent()), window, cx);
        });
        self.set_brightness(level, cx);
        cx.stop_propagation();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the Effects page's target across a new state: kept while its device is ready,
    /// every ready device once it left or cannot light.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_target_that_left_becomes_every_device() {
        let list = crate::sample::devices().unwrap();
        let hub = Target::Device(aurion_proto::DeviceId::new(1));
        assert_eq!(kept_target(hub, &list), hub);
        let board = Target::Device(aurion_proto::DeviceId::new(2));
        assert_eq!(kept_target(board, &list), Target::AllDevices);
        let gone = Target::Device(aurion_proto::DeviceId::new(9));
        assert_eq!(kept_target(gone, &list), Target::AllDevices);
        assert_eq!(kept_target(Target::AllDevices, &list), Target::AllDevices);
    }

    /// Checks swatch keys over two rows of nine: along a row and between rows, stopping at
    /// every edge, and a one-row grid never leaving its row.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn arrows_walk_both_swatch_rows() {
        let grid = (2, 9);
        assert_eq!(swatch_step((0, 3), "right", grid), Some((0, 4)));
        assert_eq!(swatch_step((0, 8), "right", grid), Some((0, 8)));
        assert_eq!(swatch_step((0, 0), "left", grid), Some((0, 0)));
        assert_eq!(swatch_step((0, 5), "down", grid), Some((1, 5)));
        assert_eq!(swatch_step((1, 5), "down", grid), Some((1, 5)));
        assert_eq!(swatch_step((1, 2), "up", grid), Some((0, 2)));
        assert_eq!(swatch_step((0, 2), "down", (1, 9)), Some((0, 2)));
        assert_eq!(swatch_step((0, 2), "enter", grid), None);
    }

    /// Checks the ring's drag gate: a drag sets the hue only while a press that began on the
    /// ring is held, never for a press that began on a menu row over it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_a_press_on_the_ring_drags_the_hue() {
        assert_eq!(dragged_hue(Press::Held, 0.5), Some(0.5));
        assert_eq!(dragged_hue(Press::Idle, 0.5), None);
    }

    /// Checks that slider values round down to whole percents and stay in range.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn slider_values_become_whole_percents() {
        assert_eq!(percent(42.9).percent(), 42);
        assert_eq!(percent(-3.).percent(), 0);
        assert_eq!(percent(250.).percent(), 100);
        assert_eq!(percent(0.).percent(), 0);
    }

    /// Checks that slider values round down to whole steps held to `1..=10`, typed by their
    /// parameter, and that a colour takes no slider.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn slider_values_become_steps() {
        use aurion_core::{Density, Size, Speed};
        assert_eq!(
            level(ParamId::Speed, 7.6),
            Some(Param::Speed(Speed::new(7).unwrap()))
        );
        assert_eq!(
            level(ParamId::Size, 0.),
            Some(Param::Size(Size::new(1).unwrap()))
        );
        assert_eq!(
            level(ParamId::Density, 99.),
            Some(Param::Density(Density::new(10).unwrap()))
        );
        assert_eq!(level(ParamId::Colour, 5.), None);
    }

    /// Checks that every parameter gets a control from its range alone: the step parameters
    /// a slider, the colours swatches, none both.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_parameter_gets_a_control_from_its_range() {
        let steps: Vec<ParamId> = step_params().map(|(id, _, _)| id).collect();
        assert_eq!(steps, [ParamId::Speed, ParamId::Size, ParamId::Density]);
        let colours: Vec<ParamId> = colour_params().collect();
        assert_eq!(colours, [ParamId::Colour, ParamId::Colour2]);
        for (id, min, max) in step_params() {
            assert_eq!(level(id, f32::from(max)).and_then(Param::step), Some(max));
            assert_eq!(level(id, -1.).and_then(Param::step), Some(min));
        }
    }
}
