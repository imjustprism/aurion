//! Themes as data: every colour token as a field of one [`Palette`], the built-in "Dark" and
//! "Light" palettes, the user theme file format, and the fills controls lie on.
//!
//! The active palette is a GPUI global set by the app; views read colours only through
//! [`pal`]. A user theme is a TOML file with a `name`, a `base` (`"dark"` or `"light"`) and
//! any subset of the colour fields as `#RRGGBB`; fields it leaves out come from the base.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use aurion_core::Rgb8;
use gpui_kit::{App, Global, Rgba, SharedString};

use crate::colour;
use crate::files::{self, FileError};
use crate::names::{self, NameError};

/// Which built-in palette a theme starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Base {
    /// The near-black palette.
    Dark,
    /// The white palette.
    Light,
}

/// Declares [`Palette`] with its colour fields, and [`field_mut`] and the tests' `FIELD_NAMES`
/// from the same list, so a field added to the palette is one a theme file can set.
macro_rules! palette {
    ($($(#[doc = $doc:literal])* $field:ident,)*) => {
        /// Every colour token of a theme.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub(crate) struct Palette {
            /// Whether the theme is light or dark, which decides its fills and its stage.
            pub(crate) base: Base,
            $($(#[doc = $doc])* pub(crate) $field: Rgba,)*
        }

        /// The name of every colour field, as a theme file writes it.
        #[cfg(test)]
        const FIELD_NAMES: &[&str] = &[$(stringify!($field)),*];

        /// Returns the colour field of `palette` named `name`, for setting it, or `None` when
        /// no field has that name.
        fn field_mut<'a>(palette: &'a mut Palette, name: &str) -> Option<&'a mut Rgba> {
            match name {
                $(stringify!($field) => Some(&mut palette.$field),)*
                _ => None,
            }
        }
    };
}

palette! {
    /// The window's frame: the titlebar and the rim round the container.
    window,
    /// A raised surface: popovers, menus and fields.
    center,
    /// The container under the titlebar holding the sidebar, the page and the inspector.
    panel,
    /// The stage, dark in every theme because LEDs are judged on black.
    stage,
    /// A row or button under the pointer.
    elevated,
    /// The selected row, and a pressed control.
    selected,
    /// The fill of an input.
    field,
    /// Region dividers, and the 1 px edge of a floating layer.
    border,
    /// The window's own 1 px edge, which the window manager draws: white at 7 % over the
    /// frame on a dark theme, black at 10 % on a light one, as the design draws it.
    edge,
    /// Dividers inside a dock, and tree indent guides.
    border_soft,
    /// Control outlines and hovered outlines.
    border_strong,
    /// The 3:1 boundary of an input or switch.
    control,
    /// Names, titles, values.
    text,
    /// Secondary text.
    text_2,
    /// An icon at rest: a quiet grey, dimmer than the words beside it, at least 3:1 on the
    /// frame, the card and the floating layers.
    icon,
    /// Headings and details.
    text_3,
    /// Disabled text.
    text_off,
    /// Something that works.
    ok,
    /// "Needs setup".
    warn,
    /// An entry out of range.
    red,
    /// The primary button's fill.
    primary,
    /// The primary button's text.
    on_primary,
    /// The one colour that asks for the user: the dot of a device that needs them, and the
    /// single action button of that state.
    attention,
    /// The label on an [`Palette::attention`] button.
    on_attention,
}

/// Returns the opaque colour `0xRRGGBB`.
const fn hex(value: u32) -> Rgba {
    let [_, r, g, b] = value.to_be_bytes();
    Rgba {
        r: channel(r),
        g: channel(g),
        b: channel(b),
        a: 1.,
    }
}

/// Returns the 8-bit `value` as a share of full intensity.
pub(crate) const fn channel(value: u8) -> f32 {
    let mut whole = 0.;
    let mut step = 0;
    while step < value {
        whole += 1.;
        step += 1;
    }
    whole / 255.
}

/// The built-in "Dark" palette: a monochrome near-black scale.
///
/// The window's translucent frame is the base, the content card a step lighter, the floating
/// layers (menus, the palette) another, and controls and selections are fills of white over
/// what they lie on ([`fill`]); the only hues are the LEDs, the fault colours and
/// [`Palette::attention`].
pub(crate) const DARK: Palette = Palette {
    base: Base::Dark,
    window: hex(0x0D_0D0D),
    center: hex(0x16_1616),
    panel: hex(0x1D_1D1D),
    stage: hex(0x08_0808),
    elevated: hex(0x22_2222),
    selected: hex(0x2B_2B2B),
    field: hex(0x22_2222),
    border: hex(0x34_3434),
    edge: hex(0x1E_1E1E),
    border_soft: hex(0x22_2222),
    border_strong: hex(0x3D_3D3D),
    control: hex(0x7A_7A7A),
    text: hex(0xED_EDED),
    text_2: hex(0xA3_A3A3),
    icon: hex(0x6A_6A6A),
    text_3: hex(0x89_8989),
    text_off: hex(0x5A_5A5A),
    ok: hex(0x3D_D68C),
    warn: hex(0xF5_A623),
    red: hex(0xFF_6166),
    primary: hex(0xED_EDED),
    on_primary: hex(0x14_1414),
    attention: hex(0xF2_5C38),
    on_attention: hex(0x1A_0A04),
};

/// The built-in "Black" palette: the first Dark theme's near-black, neutral values, kept as
/// they were when Dark moved to its grey scale.
pub(crate) const BLACK: Palette = Palette {
    base: Base::Dark,
    window: hex(0x0A_0A0A),
    center: hex(0x00_0000),
    panel: hex(0x0A_0A0A),
    stage: hex(0x00_0000),
    elevated: hex(0x11_1111),
    selected: hex(0x1A_1A1A),
    field: hex(0x0A_0A0A),
    border: hex(0x1F_1F1F),
    edge: hex(0x1E_1E1E),
    border_soft: hex(0x1F_1F1F),
    border_strong: hex(0x2E_2E2E),
    control: hex(0x6B_6B6B),
    text: hex(0xED_EDED),
    text_2: hex(0xA1_A1A1),
    icon: hex(0x6A_6A6A),
    text_3: hex(0x8F_8F8F),
    text_off: hex(0x52_5252),
    ok: hex(0x3D_D68C),
    warn: hex(0xF5_A623),
    red: hex(0xFF_6166),
    primary: hex(0xED_EDED),
    on_primary: hex(0x0A_0A0A),
    attention: hex(0xF2_5C38),
    on_attention: hex(0x1A_0A04),
};

/// The built-in "Light" palette: white docks around a dark stage.
pub(crate) const LIGHT: Palette = Palette {
    base: Base::Light,
    window: hex(0xF0_F0EE),
    center: hex(0xFF_FFFF),
    panel: hex(0xFF_FFFF),
    stage: hex(0x0A_0A0A),
    elevated: hex(0xF4_F4F4),
    selected: hex(0xEC_ECEC),
    field: hex(0xF4_F4F4),
    border: hex(0xE6_E6E6),
    edge: hex(0xD8_D8D6),
    border_soft: hex(0xEC_ECEC),
    border_strong: hex(0xCF_CFCF),
    control: hex(0x8A_8A8A),
    text: hex(0x17_1717),
    text_2: hex(0x5C_5C5C),
    icon: hex(0x85_8585),
    text_3: hex(0x6D_6D6D),
    text_off: hex(0xA8_A8A8),
    ok: hex(0x1F_8A4C),
    warn: hex(0xA3_5200),
    red: hex(0xCB_2A2F),
    primary: hex(0x17_1717),
    on_primary: hex(0xFF_FFFF),
    attention: hex(0xF2_5C38),
    on_attention: hex(0x1A_0A04),
};

/// How strongly a fill tints what it lies on: the same step on the card, a floating layer and
/// the translucent frame, so a selected sidebar row and a selected effect read alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fill {
    /// A control's own fill: a field, a select, a segmented tray, a hovered row.
    Control,
    /// A selected row, a pressed control and a secondary button.
    Selected,
    /// A slider's track and a segmented control's chosen segment.
    Track,
}

/// Returns `fill` for `palette`: white over a dark theme, black over a light one, at the
/// fill's share (5, 9 and 13 % on dark; 4.5, 7.5 and 11 % on light).
pub(crate) const fn fill(palette: &Palette, fill: Fill) -> Rgba {
    let (level, share) = match (palette.base, fill) {
        (Base::Dark, Fill::Control) => (1., 0.05),
        (Base::Dark, Fill::Selected) => (1., 0.09),
        (Base::Dark, Fill::Track) => (1., 0.13),
        (Base::Light, Fill::Control) => (0., 0.045),
        (Base::Light, Fill::Selected) => (0., 0.075),
        (Base::Light, Fill::Track) => (0., 0.11),
    };
    Rgba {
        r: level,
        g: level,
        b: level,
        a: share,
    }
}

/// What a view is being built on: the chrome, or the dark stage inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ground {
    /// The window's panels and pages: the theme's own colours.
    Chrome,
    /// The stage and the layout canvas: the stage palette.
    Stage,
}

/// The active palette, as a GPUI global the views read, with the stage's palette and what is
/// being built now.
#[derive(Debug)]
pub(crate) struct Active {
    /// The theme's palette.
    chrome: Palette,
    /// The palette of everything drawn on the stage: [`stage_palette`] of the theme's.
    stage: Palette,
    /// What is being built now; set only for the length of [`on_stage`].
    ground: Cell<Ground>,
}

impl Active {
    /// Returns `palette` made active, with its stage palette.
    pub(crate) fn new(palette: &Palette) -> Self {
        Self {
            chrome: *palette,
            stage: stage_palette(palette),
            ground: Cell::new(Ground::Chrome),
        }
    }
}

impl Global for Active {}

/// Returns the active palette, or while [`on_stage`] builds, the stage's; "Dark" before the app
/// has set one.
pub(crate) fn pal(cx: &App) -> &Palette {
    cx.try_global::<Active>()
        .map_or(&DARK, |active| match active.ground.get() {
            Ground::Chrome => &active.chrome,
            Ground::Stage => &active.stage,
        })
}

/// Returns what `build` returns, building with the stage palette, so every card, badge, line
/// and input drawn on the dark stage takes dark colours whatever the theme.
pub(crate) fn on_stage<R>(cx: &App, build: impl FnOnce() -> R) -> R {
    let Some(active) = cx.try_global::<Active>() else {
        return build();
    };
    let before = active.ground.replace(Ground::Stage);
    let result = build();
    active.ground.set(before);
    result
}

/// Returns the palette of what is drawn on the stage under `palette`: the theme's own when it
/// is a dark theme, else "Dark" on the theme's stage colour, so nothing light glares on it.
pub(crate) const fn stage_palette(palette: &Palette) -> Palette {
    match palette.base {
        Base::Dark => *palette,
        Base::Light => Palette {
            center: palette.stage,
            stage: palette.stage,
            ..DARK
        },
    }
}

/// Returns the relative luminance of `colour`, 0 to 1.
fn luminance(colour: Rgb8) -> f32 {
    let linear = |value: u8| colour::linear(f32::from(value) / 255.);
    0.0722_f32.mul_add(
        linear(colour.b),
        0.2126_f32.mul_add(linear(colour.r), 0.7152 * linear(colour.g)),
    )
}

/// Returns the WCAG contrast ratio between `a` and `b`, 1 to 21.
pub(crate) fn contrast(a: Rgb8, b: Rgb8) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The relative luminance whose contrast with black equals its contrast with white: a centre
/// lighter than this is a light theme's.
const MIDDLE: f32 = 0.179;

/// Returns whether a theme whose centre is `center` is light or dark, so its fills tint the
/// right way and what is drawn on its stage takes dark colours when it is light.
fn base_of(center: Rgb8) -> Base {
    if luminance(center) > MIDDLE {
        Base::Light
    } else {
        Base::Dark
    }
}

/// The most bytes a theme file may have.
pub(crate) const MAX_THEME_BYTES: usize = 16 * 1024;
/// Why the themes folder, or one file in it, was not used.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LoadError {
    /// The folder or the file could not be read.
    #[error(transparent)]
    File(#[from] FileError),
    /// The file was read and refused.
    #[error("skipped, {0}")]
    Refused(#[from] ThemeError),
}

/// Returns the user themes in `dir`, the first [`MAX_THEME_FILES`] of its TOML files in name
/// order, and each file or folder problem skipped with why; a missing folder gives none.
pub(crate) fn load_user_themes(dir: &Path) -> (Vec<Theme>, Vec<(PathBuf, LoadError)>) {
    let (paths, listing) = files::toml_files(dir, MAX_THEME_FILES);
    let mut refused: Vec<(PathBuf, LoadError)> = listing
        .into_iter()
        .map(|(path, error)| (path, error.into()))
        .collect();
    let mut themes = Vec::with_capacity(paths.len());
    let mut taken = built_in();
    for path in paths {
        let read = files::read_capped(&path, MAX_THEME_BYTES).map_err(LoadError::from);
        match read.and_then(|bytes| parse_theme(&bytes, &taken).map_err(LoadError::from)) {
            Ok(theme) => {
                taken.push(theme.clone());
                themes.push(theme);
            }
            Err(error) => refused.push((path, error)),
        }
    }
    (themes, refused)
}

/// The most theme files read from the folder.
pub(crate) const MAX_THEME_FILES: usize = 32;

/// Why a theme file was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ThemeError {
    /// The file is larger than [`MAX_THEME_BYTES`].
    #[error("larger than {MAX_THEME_BYTES} bytes")]
    TooLarge,
    /// The file is not UTF-8 text.
    #[error("not UTF-8 text")]
    NotUtf8,
    /// The file is not TOML, or lacks a string `name` or a `base` of `dark` or `light`.
    #[error("not a theme: {}", .0.escape_debug())]
    Parse(String),
    /// The file names a field no theme has.
    #[error("unknown field `{}`", .0.escape_debug())]
    UnknownField(String),
    /// A colour field is not `#RRGGBB`.
    #[error("field `{}` is not a colour as #RRGGBB", .0.escape_debug())]
    BadColour(String),
    /// Another theme already has this name, or it is the name of the System choice.
    #[error("a theme named `{}` already exists", .0.escape_debug())]
    DuplicateName(String),
    /// The name breaks the rules every name keeps.
    #[error(transparent)]
    Name(#[from] NameError),
}

/// The name of the choice that follows the system's light or dark setting, which no theme may
/// take.
pub(crate) const SYSTEM: &str = "System";

/// A theme: its name and palette.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Theme {
    /// The name the settings window's theme select lists.
    pub(crate) name: SharedString,
    /// The colours.
    pub(crate) palette: Palette,
}

/// A theme's place among the themes on offer, which only [`Themes`] hands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ThemeId(usize);

impl ThemeId {
    /// The first built-in theme, "Dark", the one used until another is chosen.
    pub(crate) const DEFAULT: Self = Self(0);
    /// The built-in "Light" theme, third of [`built_in`] after Dark and Black.
    pub(crate) const LIGHT: Self = Self(2);
}

/// The themes on offer: the built-ins, then the user's, each reached by its [`ThemeId`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Themes(Vec<Theme>);

impl Themes {
    /// Returns the themes of `list`, in order; the first is the one [`ThemeId::DEFAULT`] names.
    pub(crate) const fn new(list: Vec<Theme>) -> Self {
        Self(list)
    }

    /// Returns theme `id`, if it is on offer.
    pub(crate) fn get(&self, id: ThemeId) -> Option<&Theme> {
        self.0.get(id.0)
    }

    /// Returns every theme with its id, in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (ThemeId, &Theme)> {
        self.0
            .iter()
            .enumerate()
            .map(|(at, theme)| (ThemeId(at), theme))
    }

    /// Returns the id of the theme named `name`, ignoring case.
    pub(crate) fn named(&self, name: &str) -> Option<ThemeId> {
        self.iter()
            .find(|(_, theme)| theme.name.eq_ignore_ascii_case(name))
            .map(|(id, _)| id)
    }
}

/// The built-in themes written as theme files, bundled into the app: each is parsed as a user
/// theme is, and a test checks every one parses and meets the contrast rules.
const BUNDLED: [&str; 4] = [
    include_str!("../themes/midnight.toml"),
    include_str!("../themes/ember.toml"),
    include_str!("../themes/contrast.toml"),
    include_str!("../themes/paper.toml"),
];

/// Returns the built-in themes: "Dark", "Black", "Light", then the bundled theme files in
/// order.
pub(crate) fn built_in() -> Vec<Theme> {
    let mut themes = vec![
        Theme {
            name: "Dark".into(),
            palette: DARK,
        },
        Theme {
            name: "Black".into(),
            palette: BLACK,
        },
        Theme {
            name: "Light".into(),
            palette: LIGHT,
        },
    ];
    for text in BUNDLED {
        if let Ok(theme) = parse_theme(text.as_bytes(), &themes) {
            themes.push(theme);
        }
    }
    themes
}

/// Returns the theme a file's `bytes` describe, refusing a name that `taken` already has.
///
/// # Errors
///
/// A [`ThemeError`] naming the first cause the file is refused for.
pub(crate) fn parse_theme(bytes: &[u8], taken: &[Theme]) -> Result<Theme, ThemeError> {
    if bytes.len() > MAX_THEME_BYTES {
        return Err(ThemeError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ThemeError::NotUtf8)?;
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| ThemeError::Parse(error.message().to_owned()))?;
    let name = table
        .get("name")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| ThemeError::Parse("no string `name`".to_owned()))?;
    let name = names::checked(name)?;
    let mut palette = match table.get("base").and_then(toml::Value::as_str) {
        Some("dark") => DARK,
        Some("light") => LIGHT,
        _ => {
            return Err(ThemeError::Parse(
                "`base` is not \"dark\" or \"light\"".to_owned(),
            ));
        }
    };
    for (key, value) in &table {
        if key == "name" || key == "base" {
            continue;
        }
        let slot =
            field_mut(&mut palette, key).ok_or_else(|| ThemeError::UnknownField(key.clone()))?;
        let colour = value
            .as_str()
            .filter(|written| written.starts_with('#'))
            .and_then(colour::from_hex)
            .ok_or_else(|| ThemeError::BadColour(key.clone()))?;
        *slot = colour::to_rgba(colour);
    }
    if !table.contains_key("window") {
        palette.window = palette.panel;
    }
    palette.base = base_of(colour::from_rgba(palette.center));
    if taken
        .iter()
        .any(|theme| theme.name.eq_ignore_ascii_case(name))
        || name.eq_ignore_ascii_case(SYSTEM)
    {
        return Err(ThemeError::DuplicateName(name.to_owned()));
    }
    Ok(Theme {
        name: name.to_owned().into(),
        palette,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::scratch;

    /// Returns `fill` as it is drawn over `surface`.
    fn drawn(palette: &Palette, fill: Fill, surface: Rgba) -> Rgba {
        let tint = super::fill(palette, fill);
        let blend = |top: f32, under: f32| (top - under).mul_add(tint.a, under);
        Rgba {
            r: blend(tint.r, surface.r),
            g: blend(tint.g, surface.g),
            b: blend(tint.b, surface.b),
            a: 1.,
        }
    }

    /// Checks the fills as drawn, written out.
    ///
    /// Dark's selected fill over its card is `#2A2A2A` and its second text reads 5.69:1 on
    /// it; Light's over white is `#EBEBEB` and its second text reads 5.61:1.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn text_reads_on_the_fills_drawn() {
        let dark = colour::from_rgba(drawn(&DARK, Fill::Selected, DARK.center));
        assert_eq!(dark, Rgb8::new(0x2A, 0x2A, 0x2A));
        let ratio = contrast(colour::from_rgba(DARK.text_2), dark);
        assert!((ratio - 5.69).abs() < 0.02, "{ratio}");
        let light = colour::from_rgba(drawn(&LIGHT, Fill::Selected, LIGHT.center));
        assert_eq!(light, Rgb8::new(0xEB, 0xEB, 0xEB));
        let on_light = contrast(colour::from_rgba(LIGHT.text_2), light);
        assert!((on_light - 5.61).abs() < 0.02, "{on_light}");
    }

    /// The text and surface pairs the views draw, each needing 4.5:1.
    fn text_pairs(palette: &Palette) -> Vec<(&'static str, Rgba, Rgba)> {
        let mut pairs = Vec::new();
        for (surface_name, surface) in [
            ("center", palette.center),
            ("panel", palette.panel),
            ("elevated", palette.elevated),
            ("field", palette.field),
            (
                "control on card",
                drawn(palette, Fill::Control, palette.center),
            ),
            (
                "selected on card",
                drawn(palette, Fill::Selected, palette.center),
            ),
            (
                "selected on layer",
                drawn(palette, Fill::Selected, palette.panel),
            ),
            (
                "selected on frame",
                drawn(palette, Fill::Selected, palette.window),
            ),
            ("track on card", drawn(palette, Fill::Track, palette.center)),
        ] {
            pairs.push((surface_name, palette.text, surface));
            pairs.push((surface_name, palette.text_2, surface));
        }
        for surface in [palette.center, palette.panel, palette.elevated] {
            pairs.push(("text_3", palette.text_3, surface));
            pairs.push(("warn", palette.warn, surface));
            pairs.push(("red", palette.red, surface));
        }
        pairs.push(("window", palette.text_3, palette.window));
        pairs.push(("on_primary", palette.on_primary, palette.primary));
        pairs
    }

    /// Checks the stage palette: a dark theme's own, and on a light theme "Dark" on the
    /// theme's stage, with text readable on its cards and its ground in every built-in theme.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_stage_is_dark_in_every_theme() {
        assert_eq!(stage_palette(&DARK), DARK);
        let light = stage_palette(&LIGHT);
        assert_eq!(light.panel, DARK.panel);
        assert_eq!(light.text, DARK.text);
        assert_eq!(light.warn, DARK.warn);
        assert_eq!((light.stage, light.center), (LIGHT.stage, LIGHT.stage));
        for theme in built_in() {
            let stage = stage_palette(&theme.palette);
            let on = |colour: Rgba| colour::from_rgba(colour);
            assert!(
                contrast(on(stage.text), on(stage.panel)) >= 4.5,
                "{}",
                theme.name
            );
            assert!(
                contrast(on(stage.text), on(stage.stage)) >= 4.5,
                "{}",
                theme.name
            );
        }
    }

    /// Checks the lights' page header, on the stage colour, in every built-in theme.
    ///
    /// Its refusal in red and its frame rate in the second text colour of the stage palette
    /// reach 4.5:1, where Light's own red gives 3.7:1 and its second text 2.3:1.
    ///
    /// # Panics
    ///
    /// When the check fails; the message names the theme.
    #[test]
    fn the_stage_header_reads_in_every_theme() {
        for theme in built_in() {
            let palette = theme.palette;
            let stage = stage_palette(&palette);
            for (name, ink) in [("red", stage.red), ("text_2", stage.text_2)] {
                let ratio = contrast(colour::from_rgba(ink), colour::from_rgba(palette.stage));
                assert!(ratio >= 4.5, "{} {name}: {ratio}", theme.name);
            }
        }
    }

    /// Checks every text pair at 4.5:1 and every control boundary at 3:1, in each built-in
    /// theme.
    ///
    /// # Panics
    ///
    /// When a pair falls short; the message names it.
    #[test]
    fn built_in_themes_meet_contrast() {
        for theme in built_in() {
            let palette = theme.palette;
            for (name, text, surface) in text_pairs(&palette) {
                let ratio = contrast(colour::from_rgba(text), colour::from_rgba(surface));
                assert!(ratio >= 4.5, "{} {name}: {ratio}", theme.name);
            }
            let label = contrast(
                colour::from_rgba(stage_palette(&palette).text_3),
                colour::from_rgba(palette.stage),
            );
            assert!(label >= 4.5, "{} stage label: {label}", theme.name);
            for surface in [palette.window, palette.center, palette.panel] {
                let ratio = contrast(colour::from_rgba(palette.icon), colour::from_rgba(surface));
                assert!(ratio >= 3., "{} icon: {ratio}", theme.name);
            }
            for surface in [palette.center, palette.panel, palette.field] {
                let ratio = contrast(
                    colour::from_rgba(palette.control),
                    colour::from_rgba(surface),
                );
                assert!(ratio >= 3., "{} control: {ratio}", theme.name);
            }
        }
    }

    /// Checks the icon at rest, its value and contrast written out.
    ///
    /// `#6A6A6A` on Dark: 3.59:1 on its frame, 3.35:1 on its card and 3.12:1 on its floating
    /// layers; `#858585` on Light: 3.23:1 on its frame and 3.69:1 on white; dimmer than the
    /// third text colour on both.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn icons_rest_dim_but_seen() {
        let ratio = |a: Rgba, b: Rgba| contrast(colour::from_rgba(a), colour::from_rgba(b));
        assert_eq!(DARK.icon, hex(0x6A_6A6A));
        assert_eq!(LIGHT.icon, hex(0x85_8585));
        let near = |got: f32, want: f32| (got - want).abs() < 0.01;
        assert!(near(ratio(DARK.icon, DARK.window), 3.59));
        assert!(near(ratio(DARK.icon, DARK.center), 3.35));
        assert!(near(ratio(DARK.icon, DARK.panel), 3.12));
        assert!(near(ratio(LIGHT.icon, LIGHT.window), 3.23));
        assert!(near(ratio(LIGHT.icon, LIGHT.center), 3.69));
        assert!(ratio(DARK.icon, DARK.center) < ratio(DARK.text_3, DARK.center));
        assert!(ratio(LIGHT.icon, LIGHT.center) < ratio(LIGHT.text_3, LIGHT.center));
    }

    /// Checks the window's edge and the floating layers' edge, written out.
    ///
    /// As the boards draw them: Dark's `#1E1E1E` white at 7 % over its frame and `#343434`
    /// white at 10 % over a layer, Light's `#D8D8D6` and `#E6E6E6` black at 10 %.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_window_edge_is_the_designs() {
        let over = |frame: u8, top: u8, share: f32| {
            let blend = (f32::from(top) - f32::from(frame)).mul_add(share, f32::from(frame));
            blend.round()
        };
        assert!((over(0x0D, 0xFF, 0.07) - 30.).abs() < f32::EPSILON);
        assert_eq!(DARK.edge, hex(0x1E_1E1E));
        assert!((over(0xF0, 0x00, 0.10) - 216.).abs() < f32::EPSILON);
        assert_eq!(LIGHT.edge, hex(0xD8_D8D6));
        assert!((over(0x1D, 0xFF, 0.10) - 52.).abs() < f32::EPSILON);
        assert_eq!(DARK.border, hex(0x34_3434));
        assert!((over(0xFF, 0x00, 0.10) - 230.).abs() < f32::EPSILON);
        assert_eq!(LIGHT.border, hex(0xE6_E6E6));
    }

    /// Checks theme ids: Dark is the default, every id the list hands out finds its theme in
    /// order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn themes_are_found_by_id() {
        let themes = Themes::new(built_in());
        let dark = themes.get(ThemeId::DEFAULT).map(|theme| theme.name.clone());
        assert_eq!(dark.as_deref(), Some("Dark"));
        let names: Vec<&str> = themes.iter().map(|(_, theme)| &*theme.name).collect();
        assert_eq!(
            names,
            [
                "Dark", "Black", "Light", "Midnight", "Ember", "Contrast", "Paper"
            ]
        );
        let light = themes.named("LIGHT").and_then(|id| themes.get(id));
        assert_eq!(light.map(|theme| theme.palette), Some(LIGHT));
        assert_eq!(themes.named("Slate"), None);
        for (id, theme) in themes.iter() {
            assert_eq!(themes.get(id), Some(theme));
        }
    }

    /// Checks the folder: the first 32 theme files load and the 33rd is reported once.
    ///
    /// The themes load in name order, an upper-case extension counts, a folder named like a
    /// theme is refused as not a file, and other files are passed over.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_folder_is_read_up_to_its_cap() {
        let dir = scratch("themes-cap");
        for index in 0..33 {
            let text = format!("name = \"T{index:02}\"\nbase = \"dark\"\n");
            std::fs::write(dir.join(format!("t{index:02}.toml")), text).unwrap();
        }
        std::fs::write(dir.join("notes.txt"), "not a theme").unwrap();
        let (themes, refused) = load_user_themes(&dir);
        assert_eq!(themes.len(), 32);
        assert_eq!(themes[0].name, "T00");
        assert_eq!(refused.len(), 1);
        assert!(matches!(
            refused[0],
            (_, LoadError::File(FileError::TooMany(32)))
        ));
        let small = scratch("themes-kinds");
        std::fs::write(
            small.join("Upper.TOML"),
            "name = \"Upper\"\nbase = \"light\"\n",
        )
        .unwrap();
        std::fs::create_dir(small.join("folder.toml")).unwrap();
        let (kinds, passed) = load_user_themes(&small);
        assert_eq!(kinds.len(), 1);
        assert_eq!(kinds[0].name, "Upper");
        assert_eq!(passed.len(), 1);
        assert!(matches!(
            passed[0],
            (_, LoadError::File(FileError::NotAFile))
        ));
        std::fs::remove_dir_all(dir).unwrap();
        std::fs::remove_dir_all(small).unwrap();
    }

    /// Checks the folder's own failures: a missing folder gives nothing and says nothing, and
    /// a path that is a file, not a folder, is reported as one listing error.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn folder_failures_are_reported_once() {
        let dir = scratch("themes-listing");
        let (none, quiet) = load_user_themes(&dir.join("missing"));
        assert!(none.is_empty() && quiet.is_empty());
        let file = dir.join("themes");
        std::fs::write(&file, "a file").unwrap();
        let (themes, refused) = load_user_themes(&file);
        assert_eq!(themes, Vec::new());
        assert_eq!(refused.len(), 1);
        assert!(matches!(
            refused[0],
            (_, LoadError::File(FileError::Listing(_)))
        ));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Checks theme names: trimmed, refused by the shared name rules, and refused when they
    /// take the System choice's name or a built-in's in any case.
    ///
    /// A refusal that quotes the file escapes what it quotes.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn theme_names_are_trimmed_and_checked() {
        let taken = built_in();
        let named = |name: &str| {
            parse_theme(
                format!("name = \"{name}\"\nbase = \"dark\"\n").as_bytes(),
                &taken,
            )
        };
        assert_eq!(named("  Dusk ").unwrap().name, "Dusk");
        assert_eq!(named("   "), Err(ThemeError::Name(NameError::Empty)));
        assert_eq!(
            named("Two\\nlines"),
            Err(ThemeError::Name(NameError::Character('\n')))
        );
        assert_eq!(
            named("system"),
            Err(ThemeError::DuplicateName("system".to_owned()))
        );
        assert_eq!(
            named("LIGHT"),
            Err(ThemeError::DuplicateName("LIGHT".to_owned()))
        );
        assert_eq!(
            ThemeError::UnknownField("a\u{1b}[2J".to_owned()).to_string(),
            "unknown field `a\\u{1b}[2J`"
        );
    }

    /// Checks that a theme file written before the window field keeps its frame in its own
    /// panel colour, not the base's, while one that sets it keeps its own.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_theme_without_a_window_colour_frames_in_its_panel() {
        let old = b"name = \"Navy\"\nbase = \"dark\"\npanel = \"#0A0E17\"\n";
        let navy = parse_theme(old, &built_in()).unwrap().palette;
        assert_eq!(colour::from_rgba(navy.window), Rgb8::new(10, 14, 23));
        let set = b"name = \"Rim\"\nbase = \"dark\"\nwindow = \"#010203\"\n";
        let rim = parse_theme(set, &built_in()).unwrap().palette;
        assert_eq!(colour::from_rgba(rim.window), Rgb8::new(1, 2, 3));
        assert_eq!(colour::from_rgba(DARK.window), Rgb8::new(13, 13, 13));
        assert_eq!(colour::from_rgba(DARK.panel), Rgb8::new(29, 29, 29));
    }

    /// Checks that a theme file can set every colour field of the palette, each to itself.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_field_is_reachable_from_a_theme() {
        assert_eq!(FIELD_NAMES.len(), 24);
        for (index, name) in FIELD_NAMES.iter().enumerate() {
            let value = u8::try_from(index).unwrap() + 1;
            let text = format!("name = \"F\"\nbase = \"dark\"\n{name} = \"#0000{value:02X}\"\n");
            let mut theme = parse_theme(text.as_bytes(), &built_in()).unwrap().palette;
            let set = field_mut(&mut theme, name).copied().map(colour::from_rgba);
            assert_eq!(set, Some(Rgb8::new(0, 0, value)), "{name}");
        }
        let mut dark = DARK;
        assert!(field_mut(&mut dark, "glow").is_none());
    }

    /// Checks the built-ins' order and that Black keeps the first Dark theme's near-black
    /// values: Black right after Dark, its name taken from user themes.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn black_keeps_the_near_black_look() {
        let themes = built_in();
        let names: Vec<&str> = themes.iter().map(|theme| theme.name.as_ref()).collect();
        assert_eq!(names.get(..3), Some(["Dark", "Black", "Light"].as_slice()));
        assert_eq!(BLACK.center, hex(0x00_0000));
        assert_eq!(BLACK.panel, hex(0x0A_0A0A));
        assert_eq!(BLACK.selected, hex(0x1A_1A1A));
        assert_eq!(BLACK.text_3, hex(0x8F_8F8F));
        let taken = parse_theme(b"name = \"black\"\nbase = \"dark\"\n", &themes);
        assert!(matches!(taken, Err(ThemeError::DuplicateName(_))));
    }

    /// Checks that a theme is light or dark by its centre, not by the `base` it starts from: a
    /// dark base with a white centre tints its fills dark, and draws on its stage in the Dark
    /// palette.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_centre_decides_light_or_dark() {
        let white = parse_theme(
            b"name = \"Sheet\"\nbase = \"dark\"\ncenter = \"#FFFFFF\"\n",
            &built_in(),
        )
        .unwrap()
        .palette;
        assert_eq!(white.base, Base::Light);
        assert_eq!(stage_palette(&white).text, DARK.text);
        assert_eq!(fill(&white, Fill::Selected).r, 0.);
        let ink = parse_theme(
            b"name = \"Ink\"\nbase = \"light\"\ncenter = \"#101010\"\n",
            &built_in(),
        )
        .unwrap()
        .palette;
        assert_eq!(ink.base, Base::Dark);
        assert_eq!(stage_palette(&ink), ink);
    }

    /// Checks a good theme: fields it sets change, the rest come from its base.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_theme_overrides_its_base() {
        let theme = parse_theme(
            b"name = \"Slate\"\nbase = \"dark\"\ncenter = \"#22252B\"\n",
            &built_in(),
        )
        .unwrap();
        assert_eq!(theme.name, "Slate");
        assert_eq!(
            colour::from_rgba(theme.palette.center),
            Rgb8::new(0x22, 0x25, 0x2B)
        );
        assert_eq!(theme.palette.panel, DARK.panel);
    }

    /// Checks each kind of refused theme file, one input per cause.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn hostile_theme_files_are_refused() {
        let taken = built_in();
        let parse = |text: &[u8]| parse_theme(text, &taken);
        assert_eq!(
            parse(&vec![b' '; MAX_THEME_BYTES + 1]),
            Err(ThemeError::TooLarge)
        );
        assert_eq!(parse(b"name = \"x\xff\""), Err(ThemeError::NotUtf8));
        assert!(matches!(parse(b"name = "), Err(ThemeError::Parse(_))));
        assert!(matches!(
            parse(b"name = \"A\"\nbase = \"blue\""),
            Err(ThemeError::Parse(_))
        ));
        assert_eq!(
            parse(b"name = \"A\"\nbase = \"dark\"\nglow = \"#FFFFFF\""),
            Err(ThemeError::UnknownField("glow".to_owned()))
        );
        assert_eq!(
            parse(b"name = \"A\"\nbase = \"dark\"\ntext = \"FFFFFF\""),
            Err(ThemeError::BadColour("text".to_owned()))
        );
        assert_eq!(
            parse(b"name = \"A\"\nbase = \"dark\"\ntext = 7"),
            Err(ThemeError::BadColour("text".to_owned()))
        );
        assert_eq!(
            parse(b"name = \"dark\"\nbase = \"dark\""),
            Err(ThemeError::DuplicateName("dark".to_owned()))
        );
    }
}
