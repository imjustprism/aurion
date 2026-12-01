//! The window's see-through look: which material shows behind it, and how much of it shows
//! through the frame.
//!
//! Translucency is the window's alone: the frame, under the titlebar and the sidebar, is
//! painted in its colour at the alpha [`frame()`] gives, over the material Windows draws behind
//! the window; the content card is solid. Nothing inside the window is blurred, glows or
//! fades. The app's own choice of both, and showing it on its windows, sit here too.

use gpui_kit::{Context, Rgba, Window, WindowBackgroundAppearance};

use aurion_core::Rgb8;
use aurion_hal::frame::{self, EdgeColour, WindowHandle};
use raw_window_handle::RawWindowHandle;

use crate::app::Lights;
use crate::colour;
use crate::fade;
use crate::palette::{Base, Fill, Palette, contrast, fill};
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
/// Solid when opaque, else 85, 75 or 65 percent as `transparency` says, so the blurred desktop
/// shows through the sidebar and the titlebar. 65% is as far as it goes: past it the text on
/// the frame falls under 4.5:1 over a white desktop. The content card over it is solid.
pub(crate) const fn frame(material: Material, transparency: Transparency) -> f32 {
    match (material, transparency) {
        (Material::Opaque, _) => 1.,
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Subtle) => 0.85,
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Default) => 0.75,
        (Material::Blurred | Material::Transparent | Material::Mica, Transparency::Strong) => 0.65,
    }
}

/// Returns the desktop behind the frame that makes it hardest to read on: white behind a
/// dark theme, black behind a light one.
const fn worst_backdrop(base: Base) -> Rgba {
    let level = match base {
        Base::Dark => 1.,
        Base::Light => 0.,
    };
    Rgba {
        r: level,
        g: level,
        b: level,
        a: 1.,
    }
}

/// Returns `frame` painted at `alpha` over `backdrop`, as the window shows it.
fn over(frame: Rgba, alpha: f32, backdrop: Rgba) -> Rgb8 {
    let blend = |front: f32, back: f32| (front - back).mul_add(alpha, back);
    colour::from_rgba(Rgba {
        r: blend(frame.r, backdrop.r),
        g: blend(frame.g, backdrop.g),
        b: blend(frame.b, backdrop.b),
        a: 1.,
    })
}

/// The contrast an icon at rest needs against what it is drawn on.
const ICON_CONTRAST: f32 = 3.;
/// The contrast a field's placeholder needs against the field, as text.
const TEXT_CONTRAST: f32 = 4.5;

/// Returns the colour of an icon at rest on the frame of `palette` painted at `alpha`.
///
/// It is the theme's icon grey while that keeps 3:1 against the frame over both the worst
/// desktop and the solid frame; else the first of 32 steps from the icon grey toward the text
/// colour that does, so on a see-through frame an icon at rest is as quiet as it can be and
/// still seen.
pub(crate) fn glass_icon(palette: &Palette, alpha: f32) -> Rgba {
    let frame = [
        over(palette.window, alpha, worst_backdrop(palette.base)),
        colour::from_rgba(palette.window),
    ];
    quietest(palette, (palette.icon, ICON_CONTRAST), &frame)
}

/// Returns the colour of a placeholder in a field on the frame of `palette` painted at
/// `alpha`.
///
/// It is the quiet text tone while that keeps 4.5:1 against the field at rest and focused,
/// over both the worst desktop and the solid frame; else the first step toward the text
/// colour that does.
pub(crate) fn glass_placeholder(palette: &Palette, alpha: f32) -> Rgba {
    let backdrops = [
        over(palette.window, alpha, worst_backdrop(palette.base)),
        colour::from_rgba(palette.window),
    ];
    let fields: Vec<Rgb8> = [Fill::Frame, Fill::Control]
        .into_iter()
        .flat_map(|field| backdrops.map(|under| over_rgb(fill(palette, field), under)))
        .collect();
    quietest(palette, (palette.text_3, TEXT_CONTRAST), &fields)
}

/// Returns `top`, a fill with its own alpha, over the opaque `under`.
fn over_rgb(top: Rgba, under: Rgb8) -> Rgb8 {
    over(top, top.a, colour::to_rgba(under))
}

/// Returns `rest`, or the first of 32 steps from it toward `palette`'s text colour, that keeps
/// `need` against every colour of `grounds`; the text colour when none does.
fn quietest(palette: &Palette, (rest, need): (Rgba, f32), grounds: &[Rgb8]) -> Rgba {
    std::iter::once(rest)
        .chain((1..=32_u8).map(|step| fade::mix(rest, palette.text, f32::from(step) / 32.)))
        .find(|candidate| {
            let ink = colour::from_rgba(*candidate);
            grounds.iter().all(|ground| contrast(ink, *ground) >= need)
        })
        .unwrap_or(palette.text)
}

/// Returns `colour` at `alpha`.
pub(crate) const fn at(colour: Rgba, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..colour }
}

/// Asks the system to draw `window` with round corners and its 1 px edge in `palette`'s edge
/// colour; a refusal, as on Windows before 11, is reported and the system's frame kept.
pub(crate) fn round_window(window: &Window, palette: &Palette) {
    let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let edge = colour::from_rgba(palette.edge);
    let edge = EdgeColour {
        r: edge.r,
        g: edge.g,
        b: edge.b,
    };
    if let Err(error) = frame::set_frame(WindowHandle(win32.hwnd), edge) {
        crate::report(&error);
    }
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

    /// Checks the frame's alpha: solid when opaque, and 85, 75 and 65 percent at the three
    /// transparencies, whatever the material.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_frame_is_as_solid_as_the_design() {
        assert!((frame(Material::Opaque, Transparency::Strong) - 1.).abs() < f32::EPSILON);
        let at = |transparency| frame(Material::Blurred, transparency);
        assert!((at(Transparency::Subtle) - 0.85).abs() < f32::EPSILON);
        assert!((at(Transparency::Default) - 0.75).abs() < f32::EPSILON);
        assert!((at(Transparency::Strong) - 0.65).abs() < f32::EPSILON);
        let mica = frame(Material::Mica, Transparency::Default);
        assert!((mica - 0.75).abs() < f32::EPSILON);
    }

    /// Checks the search fields' fill on the frame and the placeholder on it, written out.
    ///
    /// The frame fill is white at 3% on Dark and black at 2.7% on Light, under the 5% and
    /// 4.5% control fill. The placeholder keeps 4.5:1 against the field at rest and focused
    /// over the worst desktop, in the quiet text tone where that reads (Dark's solid frame),
    /// near the text colour over a white desktop at 65% (`#E8E8E8`), and a step darker than
    /// Light's quiet tone even on its solid frame (`#666666`).
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_placeholder_reads_on_the_frame_field() {
        use crate::palette::{DARK, LIGHT};
        let white = Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 0.03,
        };
        assert_eq!(fill(&DARK, Fill::Frame), white);
        let black = Rgba {
            r: 0.,
            g: 0.,
            b: 0.,
            a: 0.027,
        };
        assert_eq!(fill(&LIGHT, Fill::Frame), black);
        assert_eq!(
            over_rgb(fill(&DARK, Fill::Frame), colour::from_rgba(DARK.window)),
            Rgb8::new(0x14, 0x14, 0x14)
        );
        assert_eq!(glass_placeholder(&DARK, 1.), DARK.text_3);
        for (palette, alpha, expected) in [
            (&DARK, 0.65, Rgb8::new(0xE8, 0xE8, 0xE8)),
            (&LIGHT, 0.65, Rgb8::new(0x2D, 0x2D, 0x2D)),
            (&LIGHT, 1., Rgb8::new(0x66, 0x66, 0x66)),
        ] {
            let ink = colour::from_rgba(glass_placeholder(palette, alpha));
            assert_eq!(ink, expected);
            let worst = over(palette.window, alpha, worst_backdrop(palette.base));
            for field in [Fill::Frame, Fill::Control] {
                let under = over_rgb(fill(palette, field), worst);
                assert!(contrast(ink, under) >= 4.5, "{alpha} {under:?}");
            }
        }
    }

    /// Checks the frame's worst case at each transparency, its values written out.
    ///
    /// The frame over a white desktop on Dark and a black one on Light, the text on it at
    /// least 4.5:1, and the icon at rest the grey that keeps 3:1, the theme's own grey when the
    /// frame is solid.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_frame_reads_over_the_worst_desktop() {
        use crate::palette::{DARK, LIGHT};
        let ratio = |a: Rgb8, b: Rgb8| (contrast(a, b) * 100.).round() / 100.;
        let grey = |value: u8| Rgb8::new(value, value, value);
        let dark = [
            (0.85, 49, 11.11, 0x7E),
            (0.75, 73, 7.69, 0x99),
            (0.65, 97, 5.29, 0xB7),
        ];
        for (alpha, behind, text, icon) in dark {
            let worst = over(DARK.window, alpha, worst_backdrop(Base::Dark));
            assert_eq!(worst, grey(behind), "{alpha}");
            assert!((ratio(colour::from_rgba(DARK.text), worst) - text).abs() < 0.02);
            assert_eq!(
                colour::from_rgba(glass_icon(&DARK, alpha)),
                grey(icon),
                "{alpha}"
            );
        }
        let light = [
            (0.85, 204, 11.16, 0x70),
            (0.75, 180, 8.65, 0x5F),
            (0.65, 155, 6.45, 0x4B),
        ];
        for (alpha, behind, text, icon) in light {
            let worst = over(LIGHT.window, alpha, worst_backdrop(Base::Light));
            assert_eq!(worst.r, behind, "{alpha}");
            assert!((ratio(colour::from_rgba(LIGHT.text), worst) - text).abs() < 0.02);
            assert_eq!(
                colour::from_rgba(glass_icon(&LIGHT, alpha)).r,
                icon,
                "{alpha}"
            );
        }
        assert_eq!(glass_icon(&DARK, 1.), DARK.icon);
        assert_eq!(glass_icon(&LIGHT, 1.), LIGHT.icon);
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
