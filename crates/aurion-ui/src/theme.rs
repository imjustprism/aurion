//! The design tokens of `docs/design/ui.md` section 4, and the theme built from them.
//!
//! Sizes, radii, type styles and the bundled fonts; colours are theme data in
//! [`crate::palette`], except the few that belong to the always-dark stage. There is no fixed
//! brand hue: the accent follows the selected lights and is worked out each render.

use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

use aurion_core::Rgb8;
use gpui_kit::base::{ReduceMotionPreference, set_reduce_motion_preference};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{
    App, Font, FontFeatures, FontStyle, FontWeight, Pixels, Rgba, SharedString, Styled, TextRun, px,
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
/// A fan's frame on the always-dark stage. `#0E0E0E`.
pub(crate) const FAN_FRAME: Rgba = grey(14);
/// A fan's frame edge and screws, a known strip's stub and the card's outline. `#1F1F1F`.
pub(crate) const FAN_EDGE: Rgba = grey(31);
/// The darker of a fan's two blade greys. `#151515`.
pub(crate) const BLADE_DARK: Rgba = grey(21);
/// The lighter of a fan's two blade greys. `#1C1C1C`.
pub(crate) const BLADE_LIGHT: Rgba = grey(28);
/// A fan's hub. `#111111`.
pub(crate) const FAN_HUB: Rgba = grey(17);

/// Returns the opaque grey of 8-bit `level`.
const fn grey(level: u8) -> Rgba {
    let mut share = 0.;
    let mut step = 0;
    while step < level {
        share += 1.;
        step += 1;
    }
    Rgba {
        r: share / 255.,
        g: share / 255.,
        b: share / 255.,
        a: 1.,
    }
}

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
const FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf"),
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

/// The text styles; there are no others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    /// Sans `SemiBold` 18/24 in the text colour: a page's title in its header.
    Page,
    /// Sans `SemiBold` 15/20 in the text colour: a stage message's heading.
    Title,
    /// Sans Medium 13/18 in the text colour: the brand, a selected or emphasised name.
    Strong,
    /// Sans Regular 13/18 in the text colour: rows, sentences, typed words.
    Ui,
    /// Sans Regular 12/16 in the second text colour: the header's facts, details, counts.
    Small,
    /// Sans Medium 11/14 in the third text colour: section headings.
    Heading,
    /// Sans Medium 12.5/16 in the text colour: button labels.
    Label,
    /// Sans Medium 11/14 in the second text colour: badges.
    Badge,
    /// Mono Regular 12/16 in the second text colour: hex colours and ids, such as a USB id or
    /// a header's printed name; every other number is set in the sans faces' tabular figures.
    Data,
}

impl Face {
    /// Returns the style's family, weight, size and line height in pixels, and colour.
    const fn metrics(self) -> (Family, FontWeight, f32, f32, Ink) {
        match self {
            Self::Page => (Family::Sans, FontWeight::SEMIBOLD, 18., 24., Ink::Text),
            Self::Title => (Family::Sans, FontWeight::SEMIBOLD, 15., 20., Ink::Text),
            Self::Strong => (Family::Sans, FontWeight::MEDIUM, 13., 18., Ink::Text),
            Self::Ui => (Family::Sans, FontWeight::NORMAL, 13., 18., Ink::Text),
            Self::Small => (Family::Sans, FontWeight::NORMAL, 12., 16., Ink::Text2),
            Self::Heading => (Family::Sans, FontWeight::MEDIUM, 11., 14., Ink::Text3),
            Self::Label => (Family::Sans, FontWeight::MEDIUM, 12.5, 16., Ink::Text),
            Self::Badge => (Family::Sans, FontWeight::MEDIUM, 11., 14., Ink::Text2),
            Self::Data => (Family::Mono, FontWeight::NORMAL, 12., 16., Ink::Text2),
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

/// The titlebar's height; the window buttons are as tall.
pub(crate) const TITLEBAR: Pixels = px(40.);
/// The lights' page header while it has a refusal or the frame rate to say: one line.
pub(crate) const LINE_HEADER: Pixels = px(32.);
/// The window frame round the container: its sides and bottom, and the container's corner
/// radius, so the container's corners sit concentric with the window's 8 px ones.
pub(crate) const FRAME: Pixels = px(4.);
/// A window button's width.
pub(crate) const WINDOW_BUTTON: Pixels = px(28.);
/// A titlebar icon button, square: the page shortcuts, the inspector's toggle and the
/// window buttons alike.
pub(crate) const TITLE_BUTTON: Pixels = px(28.);
/// The gap between the titlebar's groups of icon buttons, as the K6 design draws it.
pub(crate) const GROUP_GAP: Pixels = px(10.);
/// A page's header: its title over its facts line.
pub(crate) const HEADER: Pixels = px(64.);
/// The room between the window's edge or a panel and what a page shows: the header's sides
/// and the stage card's margins.
pub(crate) const GUTTER: Pixels = px(16.);
/// A list, tree, menu or option row.
pub(crate) const ROW: Pixels = px(28.);
/// A row of the sidebar's and the settings window's lists, as the K6 design draws it.
pub(crate) const LIST_ROW: Pixels = px(30.);
/// A section header, and a key and value row.
pub(crate) const LINE: Pixels = px(24.);
/// A compact button or icon button, the default in docks, toolbars and bars.
pub(crate) const COMPACT: Pixels = px(24.);
/// A button in a form.
pub(crate) const FORM: Pixels = px(28.);
/// An input, a select's trigger and a segmented control.
pub(crate) const FIELD: Pixels = px(28.);
/// A badge, and a key cap.
pub(crate) const BADGE: Pixels = px(18.);
/// An icon in a row, a header or the titlebar; even, so it centres on
/// whole pixels.
pub(crate) const ICON: Pixels = px(16.);
/// One tree level's indent.
pub(crate) const INDENT: Pixels = px(16.);
/// A status dot, and the live colour dot on a rail button.
pub(crate) const DOT: Pixels = px(6.);
/// A device's live colour dot in the tree.
pub(crate) const COLOUR_DOT: Pixels = px(10.);
/// A colour swatch.
pub(crate) const SWATCH: Pixels = px(16.);
/// The brand mark.
pub(crate) const MARK: Pixels = px(16.);
/// The left dock's width: at opening, at least and at most.
pub(crate) const LEFT_DOCK: (f32, f32, f32) = (256., 200., 420.);
/// The left dock's width closed to its icon rail.
pub(crate) const RAIL: f32 = 48.;
/// A rail button and the icon box of a navigation row: its hit area, square.
pub(crate) const RAIL_BUTTON: Pixels = px(32.);
/// The right dock's width: at opening, at least and at most.
pub(crate) const RIGHT_DOCK: (f32, f32, f32) = (280., 260., 460.);
/// The width of a dock divider's grab area.
pub(crate) const DIVIDER_GRAB: Pixels = px(5.);
/// The hex colour input's width.
pub(crate) const HEX_INPUT_WIDTH: Pixels = px(96.);
/// The LED count input's width.
pub(crate) const COUNT_INPUT_WIDTH: Pixels = px(72.);
/// The size the window opens at.
pub(crate) const WINDOW_OPEN: (f32, f32) = (1180., 760.);
/// The smallest the window may be made.
pub(crate) const WINDOW_MIN: (f32, f32) = (1040., 680.);
/// A hairline: every border, divider and focus outline.
pub(crate) const HAIRLINE: Pixels = px(1.);

/// The spacing scale; every gap and padding is one of these.
pub(crate) const SPACE_2: Pixels = px(2.);
/// 4 px: between rail buttons and navigation rows, inside a badge's dot gap.
pub(crate) const SPACE_4: Pixels = px(4.);
/// 6 px: the least room between two controls.
pub(crate) const SPACE_6: Pixels = px(6.);
/// 8 px: a dock's side inset, a row's padding.
pub(crate) const SPACE_8: Pixels = px(8.);
/// 12 px: a section's padding and a page's gutter.
pub(crate) const SPACE_12: Pixels = px(12.);
/// 24 px: a page's padding.
pub(crate) const SPACE_24: Pixels = px(24.);

/// The radius scale, small to large: the corner radius of controls (buttons, icon buttons,
/// inputs, selects, segmented trays, rows and tooltips).
pub(crate) const RADIUS: Pixels = px(8.);
/// The corner radius of badges, key caps, swatches and a segmented control's segments.
pub(crate) const RADIUS_SMALL: Pixels = px(6.);
/// The corner radius of cards: a page's card, menus, popovers and the stage's blocks.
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

/// Returns the first of `wanted` then `fallbacks` that the text system knows, or `wanted`.
fn family(installed: &[String], wanted: &'static str, fallbacks: &[&'static str]) -> SharedString {
    std::iter::once(wanted)
        .chain(fallbacks.iter().copied())
        .find(|name| installed.iter().any(|known| known == name))
        .unwrap_or(wanted)
        .into()
}

/// Loads the bundled fonts and installs the component theme in `palette`; the system's fonts
/// are listed only when the bundled ones did not load, to find the fallbacks.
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
    let (sans, mono) = if loaded.is_ok() {
        (SANS.into(), MONO.into())
    } else {
        let installed = cx.text_system().all_font_names();
        (
            family(&installed, SANS, &SANS_FALLBACK),
            family(&installed, MONO, &MONO_FALLBACK),
        )
    };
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
        theme.background = palette.center.into();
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

    /// Checks that a family the system lacks falls back in order, and that the wanted one
    /// wins when present.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn missing_families_fall_back_in_order() {
        let installed = ["Consolas".to_owned(), "IBM Plex Sans".to_owned()];
        assert_eq!(family(&installed, MONO, &MONO_FALLBACK), "Consolas");
        assert_eq!(family(&installed, SANS, &SANS_FALLBACK), "IBM Plex Sans");
        assert_eq!(family(&[], MONO, &MONO_FALLBACK), MONO);
    }
}
