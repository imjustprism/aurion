//! The design tokens of `docs/design/ui.md` section 4, and the theme built from them.
//!
//! Sizes, radii, type styles and the bundled fonts; colours are theme data in
//! [`crate::palette`], except the few that belong to the always-dark stage. There is no brand
//! hue: a selection is a neutral fill, and the one colour the window keeps is the attention
//! orange.

use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

use aurion_core::Rgb8;
use gpui_kit::base::{ReduceMotionPreference, set_reduce_motion_preference};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{
    App, Font, FontFeatures, FontStyle, FontWeight, Global, Pixels, Rgba, SharedString, Styled,
    TextRun, px,
};

use crate::fade::Transitions;
use crate::palette::{Active, Base, Palette, pal};

/// The window close button under the pointer, the Windows convention, in every theme.
/// `#C42B1C`.
pub(crate) const CLOSE_HOVER: Rgba = Rgba {
    r: 196. / 255.,
    g: 43. / 255.,
    b: 28. / 255.,
    a: 1.,
};
/// An LED that is off or too dark to see. The stage is dark in every theme, so this is not a
/// theme colour. `#1A1A1A`.
pub(crate) const LED_OFF: Rgb8 = Rgb8::new(26, 26, 26);
/// The outline of a fan's body and hub, and of an LED Aurion cannot show, on the always-dark
/// stage. `#3A3A3A`.
pub(crate) const STAGE_LINE: Rgba = Rgba {
    r: 58. / 255.,
    g: 58. / 255.,
    b: 58. / 255.,
    a: 1.,
};

/// The system fonts the window buttons' glyphs come from, in order: Windows 11's, then
/// Windows 10's. Neither is bundled; Windows ships them.
const CAPTION_FONTS: [&str; 2] = ["Segoe Fluent Icons", "Segoe MDL2 Assets"];
/// The size of a window button's glyph, as Windows draws its own.
pub(crate) const CAPTION_GLYPH: Pixels = px(10.);

/// The family the window buttons' glyphs are set in, found once at start.
struct CaptionFont(SharedString);

impl Global for CaptionFont {}

/// Returns the family the window buttons' glyphs are set in.
pub(crate) fn caption_font(cx: &App) -> SharedString {
    cx.try_global::<CaptionFont>()
        .map_or_else(|| CAPTION_FONTS[0].into(), |font| font.0.clone())
}

/// What the component toolkit's root paints under the whole window: nothing.
///
/// Its root fills the window with the theme's background before any view draws, which would
/// lie under the translucent frame and hide the window material; the app paints its own frame
/// and card.
const ROOT_GROUND: Rgba = Rgba {
    r: 0.,
    g: 0.,
    b: 0.,
    a: 0.,
};

/// The family for every word.
pub(crate) const SANS: &str = "IBM Plex Sans";
/// The family for numbers, hex colours and the version.
pub(crate) const MONO: &str = "IBM Plex Mono";
/// The OpenType feature that gives every digit one width, so numbers do not jitter.
const TABULAR: &str = "tnum";
/// The font features every face is set with: [`TABULAR`], built once.
static FEATURES: LazyLock<FontFeatures> =
    LazyLock::new(|| FontFeatures(Arc::new(vec![(TABULAR.to_owned(), 1)])));
/// The sans family used when IBM Plex Sans did not load.
const SANS_FALLBACK: [&str; 1] = ["Segoe UI"];
/// The mono families used, in order, when IBM Plex Mono did not load.
const MONO_FALLBACK: [&str; 2] = ["Cascadia Mono", "Consolas"];
/// The bundled IBM Plex files (SIL Open Font License 1.1, `assets/fonts/OFL.txt`): the
/// weights the faces of [`Face`] use, and no others.
const FONTS: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf"),
];

/// Which family a text style is set in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// IBM Plex Sans, or its fallback.
    Sans,
    /// IBM Plex Mono, or its fallback.
    Mono,
}

/// Which palette colour a text style is set in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    /// [`Palette::text`].
    Text,
    /// [`Palette::text_2`].
    Text2,
    /// [`Palette::text_3`].
    Text3,
}

/// The text styles; there are no others. Three sizes of the sans (20/28, 15/22, 13/18) in two
/// weights, and the mono at 13/18 and 11/16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    /// Sans Medium 20/28 in the text colour: a page's title, and the app's name on About.
    Display,
    /// Sans Medium 15/22 in the text colour: the brand, a button's label, an effect's name.
    Strong,
    /// Sans Regular 15/22 in the text colour: rows, sentences, labels, typed words.
    Ui,
    /// Sans Regular 13/18 in the second text colour: a description, a unit's name, a count.
    Small,
    /// Sans Medium 13/18 in the third text colour: the few group names left.
    Heading,
    /// Sans Medium 13/18 in the second text colour: badges and segments.
    Badge,
    /// Mono Regular 13/18 in the text colour: slider values and hex colours; every other
    /// number is set in the sans faces' tabular figures.
    Data,
    /// Mono Regular 11/16 in the third text colour: key hints such as `Ctrl K`, and ids such
    /// as a header's printed name.
    Key,
}

impl Face {
    /// Returns the style's family, weight, size and line height in pixels, and colour.
    const fn metrics(self) -> (Family, FontWeight, f32, f32, Ink) {
        match self {
            Self::Display => (Family::Sans, FontWeight::MEDIUM, 20., 28., Ink::Text),
            Self::Strong => (Family::Sans, FontWeight::MEDIUM, 15., 22., Ink::Text),
            Self::Ui => (Family::Sans, FontWeight::NORMAL, 15., 22., Ink::Text),
            Self::Small => (Family::Sans, FontWeight::NORMAL, 13., 18., Ink::Text2),
            Self::Heading => (Family::Sans, FontWeight::MEDIUM, 13., 18., Ink::Text3),
            Self::Badge => (Family::Sans, FontWeight::MEDIUM, 13., 18., Ink::Text2),
            Self::Data => (Family::Mono, FontWeight::NORMAL, 13., 18., Ink::Text),
            Self::Key => (Family::Mono, FontWeight::NORMAL, 11., 16., Ink::Text3),
        }
    }

    /// Returns the style's line height.
    pub(crate) const fn line(self) -> Pixels {
        let (_, _, _, line, _) = self.metrics();
        px(line)
    }

    /// Returns the style's family name and colour in the active theme.
    fn family_and_colour(self, cx: &App) -> (SharedString, Rgba) {
        let (family, _, _, _, ink) = self.metrics();
        let palette = pal(cx);
        let colour = match ink {
            Ink::Text => palette.text,
            Ink::Text2 => palette.text_2,
            Ink::Text3 => palette.text_3,
        };
        let family = match family {
            Family::Sans => cx.theme().font_family.clone(),
            Family::Mono => cx.theme().mono_font_family.clone(),
        };
        (family, colour)
    }

    /// Returns `element` set in this style, in its default colour; set another colour after.
    pub(crate) fn apply<E: Styled>(self, element: E, cx: &App) -> E {
        let (_, weight, size, line, _) = self.metrics();
        let (family, colour) = self.family_and_colour(cx);
        element
            .font_family(family)
            .font_weight(weight)
            .text_size(px(size))
            .line_height(px(line))
            .text_color(colour)
            .font_features(FEATURES.clone())
    }

    /// Returns a text run of `len` bytes set in this style, in its default colour, and the
    /// style's size, for text painted by hand.
    pub(crate) fn run(self, len: usize, cx: &App) -> (TextRun, Pixels) {
        let (_, weight, size, _, _) = self.metrics();
        let (family, colour) = self.family_and_colour(cx);
        let font = Font {
            family,
            features: FEATURES.clone(),
            fallbacks: None,
            weight,
            style: FontStyle::Normal,
        };
        let run = TextRun {
            len,
            font,
            color: colour.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        (run, px(size))
    }
}

/// The titlebar's height: the app button, the sidebar's toggle, the search field and the
/// window buttons, each 32 px tall, centred in it.
pub(crate) const TITLEBAR: Pixels = px(48.);
/// A window button's width: minimise, maximise and close, as Windows 11 draws its own.
pub(crate) const WINDOW_BUTTON: Pixels = px(46.);
/// A titlebar icon button, square: the sidebar's toggle.
pub(crate) const TITLE_BUTTON: Pixels = px(32.);
/// The titlebar's search field's width, centred in the window.
pub(crate) const SEARCH_WIDTH: Pixels = px(320.);
/// The sidebar's width while it shows; folded, it takes none.
pub(crate) const SIDEBAR: f32 = 240.;
/// The room between the window's edge and the card, and between the sidebar and the card.
pub(crate) const INSET: Pixels = px(8.);
/// A list, menu or option row, and a control: 32 px on the 4 px grid.
pub(crate) const ROW: Pixels = px(32.);
/// A row of the effect list beside a page's controls.
pub(crate) const EFFECT_ROW: Pixels = px(36.);
/// A row of an effect's controls: its label, its control and its value.
pub(crate) const PARAM_ROW: Pixels = px(40.);
/// A row of a name over one line under it: a setting in the settings window, a profile.
pub(crate) const TWO_LINE_ROW: Pixels = px(56.);
/// The label column of an effect's control rows.
pub(crate) const LABEL_COLUMN: Pixels = px(112.);
/// The control column of an effect's control rows: a slider, a select or the swatches.
pub(crate) const CONTROL_COLUMN: Pixels = px(244.);
/// A unit's colour bar: one per port, header or card, as tall as two rows.
pub(crate) const BAR: Pixels = px(48.);
/// A section header, and a key and value row.
pub(crate) const LINE: Pixels = px(24.);
/// A compact button or icon button, inside a floating layer.
pub(crate) const COMPACT: Pixels = px(24.);
/// A button on a page and in a form.
pub(crate) const FORM: Pixels = px(32.);
/// An input, a select's trigger and a segmented control.
pub(crate) const FIELD: Pixels = px(32.);
/// A badge, and a key cap.
pub(crate) const BADGE: Pixels = px(18.);
/// An icon in a row, a header or the titlebar; even, so it centres on
/// whole pixels.
pub(crate) const ICON: Pixels = px(16.);
/// One level's indent in a list.
pub(crate) const INDENT: Pixels = px(16.);
/// A live colour dot, and a status dot.
pub(crate) const DOT: Pixels = px(8.);
/// A colour swatch, round.
pub(crate) const SWATCH: Pixels = px(20.);
/// The brand mark.
pub(crate) const MARK: Pixels = px(16.);
/// The hex colour input's width.
pub(crate) const HEX_INPUT_WIDTH: Pixels = px(96.);
/// The LED count input's width.
pub(crate) const COUNT_INPUT_WIDTH: Pixels = px(112.);
/// The size the window opens at.
pub(crate) const WINDOW_OPEN: (f32, f32) = (1180., 760.);
/// The smallest the window may be made.
pub(crate) const WINDOW_MIN: (f32, f32) = (1040., 680.);
/// A hairline: every border, divider and focus outline.
pub(crate) const HAIRLINE: Pixels = px(1.);

/// The spacing scale, on a 4 px base; every gap and padding is one of these. 2 px: inside a
/// chip.
pub(crate) const SPACE_2: Pixels = px(2.);
/// 4 px: between rows of a list, inside a floating layer's edge.
pub(crate) const SPACE_4: Pixels = px(4.);
/// 8 px: a row's padding, between a bar and its name.
pub(crate) const SPACE_8: Pixels = px(8.);
/// 12 px: between a row's icon and its name, a field's padding.
pub(crate) const SPACE_12: Pixels = px(12.);
/// 16 px: between a control and its value, between groups of rows.
pub(crate) const SPACE_16: Pixels = px(16.);
/// 24 px: between a page's title block and what follows, the sidebar's groups.
pub(crate) const SPACE_24: Pixels = px(24.);
/// 32 px: between a page's parts.
pub(crate) const SPACE_32: Pixels = px(32.);
/// 48 px: between the effect list and the controls, round a page's content.
pub(crate) const SPACE_48: Pixels = px(48.);

/// The radius scale, small to large: the corner radius of controls (buttons, icon buttons,
/// inputs, selects, segmented trays, rows and tooltips).
pub(crate) const RADIUS: Pixels = px(8.);
/// The corner radius of a chip: badges, key caps and a segmented control's segments.
pub(crate) const RADIUS_SMALL: Pixels = px(4.);
/// The corner radius of the content card and of every floating layer: menus, popovers, the
/// command palette.
pub(crate) const RADIUS_CARD: Pixels = px(12.);

/// Returns the preset colours, each with its name.
pub(crate) const fn led_presets() -> [(&'static str, Rgb8); 9] {
    [
        ("Red", Rgb8::new(255, 59, 59)),
        ("Orange", Rgb8::new(255, 122, 26)),
        ("Yellow", Rgb8::new(255, 210, 59)),
        ("Green", Rgb8::new(59, 255, 122)),
        ("Cyan", Rgb8::new(59, 224, 255)),
        ("Blue", Rgb8::new(59, 123, 255)),
        ("Violet", Rgb8::new(138, 91, 255)),
        ("Pink", Rgb8::new(255, 59, 208)),
        ("White", Rgb8::new(255, 255, 255)),
    ]
}

/// Returns the first of `wanted` then `fallbacks` that `present` finds, or `wanted`.
fn family(
    present: impl Fn(&str) -> bool,
    wanted: &'static str,
    fallbacks: &[&'static str],
) -> SharedString {
    std::iter::once(wanted)
        .chain(fallbacks.iter().copied())
        .find(|name| present(name))
        .unwrap_or(wanted)
        .into()
}

/// Returns whether the text system holds the family `name` itself: it resolves the one name,
/// and a family it lacks resolves to a font of the default stack, under another name.
fn present(name: &str, cx: &App) -> bool {
    let system = cx.text_system();
    let id = system.resolve_font(&gpui_kit::font(name.to_owned()));
    system
        .get_font_for_id(id)
        .is_some_and(|found| found.family == name)
}

/// Loads the bundled fonts and installs the component theme in `palette`; the window buttons'
/// glyph font and, when the bundled ones did not load, the fallbacks are looked up by name.
///
/// It returns the system's reduced-motion setting as [`Transitions`], read before the
/// components' own motion is turned off, with whether the bundled fonts loaded.
///
/// The second part is the text system's error when the bundled fonts could not be added; the
/// theme is still installed, set in the fallback families.
pub(crate) fn install(palette: &Palette, cx: &mut App) -> (Transitions, gpui_kit::Result<()>) {
    let loaded = cx
        .text_system()
        .add_fonts(FONTS.map(Cow::Borrowed).to_vec());
    let found = |name: &str| present(name, cx);
    let (sans, mono) = if loaded.is_ok() {
        (SANS.into(), MONO.into())
    } else {
        (
            family(found, SANS, &SANS_FALLBACK),
            family(found, MONO, &MONO_FALLBACK),
        )
    };
    let [caption, older] = CAPTION_FONTS;
    let caption = family(found, caption, &[older]);
    cx.set_global(CaptionFont(caption));
    let transitions = if cx.reduce_motion() {
        Transitions::Skip
    } else {
        Transitions::Run
    };
    set_reduce_motion_preference(ReduceMotionPreference::Reduce, cx);
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = sans;
        theme.mono_font_family = mono;
        theme.radius = RADIUS;
        theme.radius_lg = RADIUS_CARD;
        theme.shadow = false;
        theme.focus_ring = false;
    });
    use_palette(palette, cx);
    (transitions, loaded)
}

/// Makes `palette` the active one, for the views and for the component theme the inputs and
/// tooltips read.
pub(crate) fn use_palette(palette: &Palette, cx: &mut App) {
    cx.set_global(Active::new(palette));
    let mode = match palette.base {
        Base::Dark => ThemeMode::Dark,
        Base::Light => ThemeMode::Light,
    };
    Theme::update(cx, |theme| {
        theme.mode = mode;
        theme.background = ROOT_GROUND.into();
        theme.foreground = palette.text.into();
        theme.border = palette.border.into();
        theme.input = palette.control.into();
        theme.ring = palette.text.into();
        theme.caret = palette.text.into();
        theme.selection = Rgba {
            a: 0.35,
            ..palette.text_2
        }
        .into();
        theme.muted = palette.field.into();
        theme.muted_foreground = palette.text_3.into();
        theme.popover = palette.panel.into();
        theme.popover_foreground = palette.text.into();
        theme.accent = palette.elevated.into();
        theme.accent_foreground = palette.text.into();
        theme.danger = palette.red.into();
        theme.scrollbar = palette.panel.into();
        theme.scrollbar_thumb = palette.border_strong.into();
        theme.scrollbar_thumb_hover = palette.control.into();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the toolkit's root paints nothing under the frame, so the window material
    /// shows through it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_root_paints_nothing() {
        assert!(ROOT_GROUND.a.abs() < f32::EPSILON);
    }

    /// Checks that each row height has one constant: no two of them hold the same size.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn one_constant_per_row_height() {
        let heights = [ROW, EFFECT_ROW, PARAM_ROW, TWO_LINE_ROW];
        assert_eq!(heights, [px(32.), px(36.), px(40.), px(56.)]);
        for (at, height) in heights.iter().enumerate() {
            assert!(!heights[at + 1..].contains(height));
        }
    }

    /// Checks that a family the system lacks falls back in order, and that the wanted one
    /// wins when present.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn missing_families_fall_back_in_order() {
        let installed = |name: &str| ["Consolas", "IBM Plex Sans"].contains(&name);
        assert_eq!(family(installed, MONO, &MONO_FALLBACK), "Consolas");
        assert_eq!(family(installed, SANS, &SANS_FALLBACK), "IBM Plex Sans");
        assert_eq!(family(|_| false, MONO, &MONO_FALLBACK), MONO);
    }
}
