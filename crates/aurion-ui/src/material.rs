//! The window's see-through look: which material shows behind it, and how much of it shows
//! through the frame and the container.
//!
//! Translucency is the window's alone: the frame and the container are painted in their
//! colours at the alphas [`alphas`] gives, over the material Windows draws behind the window.
//! Nothing inside the window is blurred, glows or fades. The app's own choice of both, and
//! showing it on its windows, sit here too.

use gpui_kit::{Context, Rgba, Window, WindowBackgroundAppearance};

use crate::app::Lights;
use strum::{IntoStaticStr, VariantArray};

/// What shows behind the window; its `&'static str` is the word the preference file writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Material {
    /// Nothing: the frame and the container are solid.
    Opaque,
    /// The desktop behind, blurred by Windows.
    Blurred,
    /// The desktop behind, as it is.
    Transparent,
    /// Windows 11's Mica, a blur of the wallpaper.
    Mica,
}

/// How much of the material shows through; its `&'static str` is the word the preference file
/// writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Transparency {
    /// A little.
    Subtle,
    /// As the design draws it.
    Default,
    /// The most.
    Strong,
}

impl Material {
    /// Returns the material's name in the settings window.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Opaque => "Opaque",
            Self::Blurred => "Blurred",
            Self::Transparent => "Transparent",
            Self::Mica => "Mica",
        }
    }

    /// Returns what GPUI asks Windows to draw behind the window.
    pub(crate) const fn appearance(self) -> WindowBackgroundAppearance {
        match self {
            Self::Opaque => WindowBackgroundAppearance::Opaque,
            Self::Blurred => WindowBackgroundAppearance::Blurred,
            Self::Transparent => WindowBackgroundAppearance::Transparent,
            Self::Mica => WindowBackgroundAppearance::MicaBackdrop,
        }
    }
}

impl Transparency {
    /// Returns the setting's name in the settings window.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Subtle => "Subtle",
            Self::Default => "Default",
            Self::Strong => "Strong",
        }
    }
}

/// The alphas the window's surfaces are painted at, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Alphas {
    /// The frame's: the titlebar and the rim round the container.
    pub(crate) frame: f32,
    /// The container's, painted over the frame.
    pub(crate) container: f32,
    /// The stage's, painted over the container.
    pub(crate) stage: f32,
}

/// Returns the alphas of `material` shown at `transparency`.
///
/// They are solid when opaque; else the frame and the container are a little see-through, the
/// container together with the frame under it 96.5, 94.5 or 92.5 percent solid, and the stage
/// nearly solid.
pub(crate) const fn alphas(material: Material, transparency: Transparency) -> Alphas {
    let (frame, container) = match (material, transparency) {
        (Material::Opaque, _) => (1., 1.),
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Subtle) => {
            (0.90, 0.65)
        }
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Default) => {
            (0.85, 0.633_333)
        }
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Strong) => {
            (0.81, 0.605_263)
        }
    };
    let stage = match material {
        Material::Opaque => 1.,
        Material::Blurred | Material::Transparent | Material::Mica => 0.96,
    };
    Alphas {
        frame,
        container,
        stage,
    }
}

/// Returns `colour` at `alpha`.
pub(crate) const fn at(colour: Rgba, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..colour }
}

impl Lights {
    /// Returns the alphas the window's surfaces are painted at, as the window look says.
    pub(crate) const fn alphas(&self) -> Alphas {
        alphas(self.material, self.transparency)
    }

    /// Shows `material` behind the main window and the settings window.
    pub(crate) fn choose_material(
        &mut self,
        material: Material,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.material = material;
        window.set_background_appearance(material.appearance());
        self.main
            .update(cx, |_, main, _| {
                main.set_background_appearance(material.appearance());
            })
            .unwrap_or_default();
        cx.notify();
    }

    /// Shows the window look's material at `transparency`.
    pub(crate) fn choose_transparency(
        &mut self,
        transparency: Transparency,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.transparency = transparency;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns how solid a surface `over` alpha painted on a frame of alpha `frame` is together.
    fn solid(frame: f32, over: f32) -> f32 {
        (1. - frame).mul_add(-(1. - over), 1.)
    }

    /// Returns `value` rounded to three places, so written-out percentages compare.
    fn three(value: f32) -> f32 {
        (value * 1000.).round() / 1000.
    }

    /// Checks the alphas: solid when opaque, and the frame and the container together 96.5,
    /// 94.5 and 92.5 percent solid at the three transparencies, whatever the material.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_container_is_as_solid_as_the_design() {
        let opaque = alphas(Material::Opaque, Transparency::Strong);
        assert_eq!(
            opaque,
            Alphas {
                frame: 1.,
                container: 1.,
                stage: 1.
            }
        );
        let together = |transparency| {
            let alphas = alphas(Material::Blurred, transparency);
            (alphas.frame, three(solid(alphas.frame, alphas.container)))
        };
        assert_eq!(together(Transparency::Subtle), (0.90, 0.965));
        assert_eq!(together(Transparency::Default), (0.85, 0.945));
        assert_eq!(together(Transparency::Strong), (0.81, 0.925));
        assert_eq!(alphas(Material::Mica, Transparency::Default).stage, 0.96);
    }

    /// Checks what each material asks Windows for, and the words the preference file writes.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn each_material_asks_windows_for_its_own() {
        assert_eq!(
            Material::Mica.appearance(),
            WindowBackgroundAppearance::MicaBackdrop
        );
        assert_eq!(
            Material::Opaque.appearance(),
            WindowBackgroundAppearance::Opaque
        );
        let words: Vec<&str> = Material::VARIANTS.iter().map(|&m| m.into()).collect();
        assert_eq!(words, ["opaque", "blurred", "transparent", "mica"]);
        let amounts: Vec<&str> = Transparency::VARIANTS.iter().map(|&t| t.into()).collect();
        assert_eq!(amounts, ["subtle", "default", "strong"]);
    }
}
