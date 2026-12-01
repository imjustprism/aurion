//! The window's see-through look: which material shows behind it, and how much of it shows
//! through the frame.
//!
//! Translucency is the window's alone: the frame, under the titlebar and the sidebar, is
//! painted in its colour at the alpha [`frame`] gives, over the material Windows draws behind
//! the window; the content card is solid. Nothing inside the window is blurred, glows or
//! fades. The app's own choice of both, and showing it on its windows, sit here too.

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

/// Whether the material shows through the window at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SeeThrough {
    /// Nothing does: every surface is solid, and the transparency has no effect.
    Solid,
    /// The material shows through as the transparency says.
    Shows,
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

    /// Returns whether anything shows through the window under this material.
    pub(crate) const fn see_through(self) -> SeeThrough {
        match self {
            Self::Opaque => SeeThrough::Solid,
            Self::Blurred | Self::Transparent | Self::Mica => SeeThrough::Shows,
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

/// Returns the alpha, 0 to 1, the window's frame is painted at under `material`.
///
/// Solid when opaque, else 90, 85 or 81 percent as `transparency` says, so the sidebar on the
/// frame lets the material through. The content card over it is solid.
pub(crate) const fn frame(material: Material, transparency: Transparency) -> f32 {
    match (material, transparency) {
        (Material::Opaque, _) => 1.,
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Subtle) => 0.90,
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Default) => 0.85,
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Strong) => 0.81,
    }
}

/// Returns `colour` at `alpha`.
pub(crate) const fn at(colour: Rgba, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..colour }
}

impl Lights {
    /// Returns the alpha the window's frame is painted at, as the window look says.
    pub(crate) const fn frame_alpha(&self) -> f32 {
        frame(self.material, self.transparency)
    }

    /// Shows `material` behind the main window and the settings window.
    ///
    /// `window` is the window the choice was made in, set at once; the app's other open
    /// window is set through its handle. A window that cannot be set is reported.
    pub(crate) fn choose_material(
        &mut self,
        material: Material,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.material = material;
        let appearance = material.appearance();
        window.set_background_appearance(appearance);
        let here = window.window_handle();
        let others = [Some(self.main), self.settings.window()]
            .into_iter()
            .flatten()
            .filter(|other| *other != here);
        for other in others {
            let set = other.update(cx, |_, other, _| {
                other.set_background_appearance(appearance);
            });
            if let Err(error) = set {
                crate::report(&format!("the window material could not be set: {error}"));
            }
        }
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

    /// Checks which materials show through: every one but Opaque, so the transparency is a
    /// live setting under the three others and not under Opaque.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_opaque_is_solid() {
        let solid: Vec<Material> = Material::VARIANTS
            .iter()
            .copied()
            .filter(|material| material.see_through() == SeeThrough::Solid)
            .collect();
        assert_eq!(solid, [Material::Opaque]);
    }

    /// Checks the frame's alpha: solid when opaque, and 90, 85 and 81 percent at the three
    /// transparencies, whatever the material.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_frame_is_as_solid_as_the_design() {
        assert!((frame(Material::Opaque, Transparency::Strong) - 1.).abs() < f32::EPSILON);
        let at = |transparency| frame(Material::Blurred, transparency);
        assert!((at(Transparency::Subtle) - 0.90).abs() < f32::EPSILON);
        assert!((at(Transparency::Default) - 0.85).abs() < f32::EPSILON);
        assert!((at(Transparency::Strong) - 0.81).abs() < f32::EPSILON);
        let mica = frame(Material::Mica, Transparency::Default);
        assert!((mica - 0.85).abs() < f32::EPSILON);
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
