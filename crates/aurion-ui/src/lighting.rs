//! The Lighting dock's state changes: what the selected row shows, and setting its effect,
//! parameters and brightness on the selection or on every device.

use aurion_core::{Density, EffectKind, ParamId, ParamValue, Rgb8, RunAcross, Size, Speed};
use aurion_proto::{Brightness, Lighting, Status};
use gpui_kit::{Context, KeyDownEvent, Window};

use crate::app::{ApplyTo, Lights};
use crate::colour;
use crate::kit::input::Entry;
use crate::model::{Pick, Shared, Together, together};
use crate::right;

/// The parameters set with a slider, in the order of [`Lights::levels`].
pub(crate) const LEVELS: [ParamId; 3] = [ParamId::Speed, ParamId::Size, ParamId::Density];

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
/// it, held to `1..=10`; `None` for a parameter not set with a slider.
pub(crate) fn level(id: ParamId, value: f32) -> Option<ParamValue> {
    let step = (Speed::MIN..=Speed::MAX)
        .rev()
        .find(|step| f32::from(*step) <= value)
        .unwrap_or(Speed::MIN);
    match id {
        ParamId::Speed => Speed::new(step).ok().map(ParamValue::Speed),
        ParamId::Size => Size::new(step).ok().map(ParamValue::Size),
        ParamId::Density => Density::new(step).ok().map(ParamValue::Density),
        ParamId::Colour | ParamId::Colour2 | ParamId::Direction => None,
    }
}

/// Returns the step of a slider's parameter in `value`, for placing its thumb.
pub(crate) fn step_of(value: ParamValue) -> Option<u8> {
    match value {
        ParamValue::Speed(speed) => Some(speed.get()),
        ParamValue::Size(size) => Some(size.get()),
        ParamValue::Density(density) => Some(density.get()),
        ParamValue::Colour(_) | ParamValue::Direction(_) => None,
    }
}

impl Lights {
    /// Sends the Lighting dock's changes to option `index` of [`right::APPLY_TO`]; choosing
    /// every device gives them the selected device's lighting first.
    pub(crate) fn set_apply_to(
        &mut self,
        index: usize,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some((_, target)) = right::APPLY_TO.get(index) else {
            return;
        };
        self.apply_to = *target;
        match target {
            ApplyTo::ThisDevice => {}
            ApplyTo::AllDevices => self.apply_to_all(cx),
        }
        cx.notify();
    }

    /// Returns where the Lighting dock's changes go: the selection, or every device when a
    /// device is selected and [`ApplyTo::AllDevices`] is chosen.
    pub(crate) const fn target(&self) -> Pick {
        match (self.pick(), self.apply_to) {
            (Pick::Device(_), ApplyTo::AllDevices) | (Pick::All, _) => Pick::All,
            (Pick::Device(id), ApplyTo::ThisDevice) => Pick::Device(id),
        }
    }

    /// Returns the lighting the selected row shows: one device's, or what the ready devices
    /// share.
    pub(crate) fn shown(&self, cx: &Context<'_, Self>) -> Together {
        let list = self.model.read(cx);
        match self.pick() {
            Pick::All => together(list),
            Pick::Device(id) => {
                let lighting = list.get(id).and_then(aurion_proto::Device::lighting);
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

    /// Shows the selected row's brightness and steps on the sliders and its colour in the hex
    /// input.
    pub(crate) fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let shown = self.shown(cx);
        let level = f32::from(shown.mean.map_or(100, Brightness::percent));
        self.brightness
            .update(cx, |slider, cx| slider.set_value(level, window, cx));
        let steps = match shown.params {
            Shared::Same(params) => LEVELS.map(|id| step_of(params.get(id))),
            Shared::None | Shared::Mixed => [None; 3],
        };
        for (slider, step) in self.levels.iter().zip(steps) {
            let Some(step) = step else {
                continue;
            };
            slider.update(cx, |slider, cx| {
                slider.set_value(f32::from(step), window, cx);
            });
        }
        let text = match shown.colour {
            Shared::Same(colour) => colour::to_hex(colour),
            Shared::None | Shared::Mixed => String::new(),
        };
        self.hex
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.hex_entry = Entry::Fine;
    }

    /// Changes the lighting of `target` with `edit`: one device, or every ready device for
    /// `All lights`. The stage shows it next frame.
    fn edit(&self, target: Pick, cx: &mut Context<'_, Self>, edit: impl Fn(&mut Lighting)) {
        self.model.update(cx, |list, _| {
            for device in list.devices_mut() {
                let chosen = match target {
                    Pick::All => device.status() == Status::Ready,
                    Pick::Device(id) => device.id() == id,
                };
                if let Some(lighting) = device.lighting_mut().filter(|_| chosen) {
                    edit(lighting);
                }
            }
        });
        cx.notify();
    }

    /// Returns `lighting` switched to `effect`, keeping the parameters both effects take.
    fn switch(lighting: &mut Lighting, effect: EffectKind) {
        lighting.params = lighting.params.switched(lighting.effect, effect);
        lighting.effect = effect;
    }

    /// Applies `effect` to the selected row, and shows its parameters on the controls.
    pub(crate) fn apply_effect(
        &mut self,
        effect: EffectKind,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.edit(self.target(), cx, |lighting| Self::switch(lighting, effect));
        self.sync_controls(window, cx);
    }

    /// Applies `effect` to every device that is ready to light.
    pub(crate) fn apply_effect_to_all(&self, effect: EffectKind, cx: &mut Context<'_, Self>) {
        self.edit(Pick::All, cx, |lighting| Self::switch(lighting, effect));
    }

    /// Applies the selected device's whole lighting to every device that is ready to light.
    pub(crate) fn apply_to_all(&self, cx: &mut Context<'_, Self>) {
        let Pick::Device(id) = self.pick() else {
            return;
        };
        let Some(lighting) = self
            .model
            .read(cx)
            .get(id)
            .and_then(aurion_proto::Device::lighting)
        else {
            return;
        };
        self.edit(Pick::All, cx, |each| *each = lighting);
    }

    /// Sets parameter `id` of the selected row to `value`; a value of the wrong type for `id`
    /// changes nothing.
    pub(crate) fn set_param(&self, id: ParamId, value: ParamValue, cx: &mut Context<'_, Self>) {
        self.edit(self.target(), cx, |lighting| {
            if let Ok(params) = lighting.params.with(id, value) {
                lighting.params = params;
            }
        });
    }

    /// Applies `colour` to the selected row and shows it in the hex input.
    pub(crate) fn apply_colour(
        &mut self,
        colour: Rgb8,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.set_param(ParamId::Colour, ParamValue::Colour(colour), cx);
        self.hex.update(cx, |input, cx| {
            input.set_value(colour::to_hex(colour), window, cx);
        });
        self.hex_entry = Entry::Fine;
    }

    /// Applies the fully saturated colour at `hue` turns around the wheel, red at 0.
    pub(crate) fn set_hue(&mut self, hue: f32, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.apply_colour(colour::from_hue(hue), window, cx);
    }

    /// Runs the selected row's effect along each device or across the whole layout.
    pub(crate) fn set_run(&self, run: RunAcross, cx: &mut Context<'_, Self>) {
        self.edit(self.target(), cx, |lighting| lighting.run = run);
    }

    /// Applies `level` to the selected row.
    pub(crate) fn set_brightness(&self, level: Brightness, cx: &mut Context<'_, Self>) {
        self.edit(self.target(), cx, |lighting| lighting.brightness = level);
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
        &self,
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
        assert_eq!(
            level(ParamId::Speed, 7.6),
            Some(ParamValue::Speed(Speed::new(7).unwrap()))
        );
        assert_eq!(
            level(ParamId::Size, 0.),
            Some(ParamValue::Size(Size::new(1).unwrap()))
        );
        assert_eq!(
            level(ParamId::Density, 99.),
            Some(ParamValue::Density(Density::new(10).unwrap()))
        );
        assert_eq!(level(ParamId::Colour, 5.), None);
    }
}
