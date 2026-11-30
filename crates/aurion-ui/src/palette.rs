//! Themes as data: every colour token as a field of one [`Palette`], the built-in "Dark" and
//! "Light" palettes, the user theme file format, and the accent made readable on a surface.
//!
//! The active palette is a GPUI global set by the app; views read colours only through
//! [`pal`]. A user theme is a TOML file with a `name`, a `base` (`"dark"` or `"light"`) and
//! any subset of the colour fields as `#RRGGBB`; fields it leaves out come from the base.

use std::path::{Path, PathBuf};

use aurion_core::Rgb8;
use gpui_kit::{App, Global, Rgba, SharedString};

use crate::colour;

/// Which built-in palette a theme starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Base {
    /// The near-black palette.
    Dark,
    /// The white palette.
    Light,
}

/// Whether the stage sits inset in the centre with its own frame, as it must on a light
/// centre, or fills it edge to edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageFrame {
    /// The stage fills the centre.
    Edge,
    /// The stage is inset with a hairline and rounded corners, a dark viewport.
    Inset,
}

/// Declares [`Palette`] with its colour fields, and [`field_mut`] and the tests' `FIELD_NAMES`
/// from the same list, so a field added to the palette is one a theme file can set.
macro_rules! palette {
    ($($(#[doc = $doc:literal])* $field:ident,)*) => {
        /// Every colour token of a theme.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub(crate) struct Palette {
            /// The palette the theme starts from, which decides how the accent is kept
            /// readable.
            pub(crate) base: Base,
            /// How the stage sits in the centre.
            pub(crate) frame: StageFrame,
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
    /// The workspace centre behind the tabs' bodies.
    center,
    /// Docks, the tab bar, the status bar and the titlebar.
    panel,
    /// The stage, dark in every theme because LEDs are judged on black.
    stage,
    /// A row, tab or button under the pointer.
    elevated,
    /// The selected row or tab, and a pressed control.
    selected,
    /// The fill of an input.
    field,
    /// Region dividers.
    border,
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
    /// The accent when nothing is lit.
    accent,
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
const fn channel(value: u8) -> f32 {
    let mut whole = 0.;
    let mut step = 0;
    while step < value {
        whole += 1.;
        step += 1;
    }
    whole / 255.
}

/// The built-in "Dark" palette: near-black and neutral.
pub(crate) const DARK: Palette = Palette {
    base: Base::Dark,
    frame: StageFrame::Edge,
    center: hex(0x00_0000),
    panel: hex(0x0A_0A0A),
    stage: hex(0x00_0000),
    elevated: hex(0x11_1111),
    selected: hex(0x1A_1A1A),
    field: hex(0x0A_0A0A),
    border: hex(0x1F_1F1F),
    border_soft: hex(0x1F_1F1F),
    border_strong: hex(0x2E_2E2E),
    control: hex(0x6B_6B6B),
    text: hex(0xED_EDED),
    text_2: hex(0xA1_A1A1),
    text_3: hex(0x8F_8F8F),
    text_off: hex(0x52_5252),
    ok: hex(0x3D_D68C),
    warn: hex(0xF5_A623),
    red: hex(0xFF_6166),
    primary: hex(0xED_EDED),
    on_primary: hex(0x0A_0A0A),
    accent: hex(0xED_EDED),
};

/// The built-in "Light" palette: white docks around a dark stage.
pub(crate) const LIGHT: Palette = Palette {
    base: Base::Light,
    frame: StageFrame::Inset,
    center: hex(0xFF_FFFF),
    panel: hex(0xFA_FAFA),
    stage: hex(0x0A_0A0A),
    elevated: hex(0xF2_F2F2),
    selected: hex(0xEB_EBEB),
    field: hex(0xFF_FFFF),
    border: hex(0xEA_EAEA),
    border_soft: hex(0xEA_EAEA),
    border_strong: hex(0xD4_D4D4),
    control: hex(0x8F_8F8F),
    text: hex(0x17_1717),
    text_2: hex(0x4D_4D4D),
    text_3: hex(0x6B_6B6B),
    text_off: hex(0xA8_A8A8),
    ok: hex(0x1F_8A4C),
    warn: hex(0xA3_5200),
    red: hex(0xCB_2A2F),
    primary: hex(0x17_1717),
    on_primary: hex(0xFF_FFFF),
    accent: hex(0x17_1717),
};

/// The active palette, as a GPUI global the views read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Active(pub(crate) Palette);

impl Global for Active {}

/// Returns the active palette; "Dark" before the app has set one.
pub(crate) fn pal(cx: &App) -> &Palette {
    cx.try_global::<Active>().map_or(&DARK, |active| &active.0)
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

/// Returns whether a theme whose centre is `center` is light or dark, so its accent is kept
/// readable in the right direction and its stage framed as that kind of theme frames it.
fn base_of(center: Rgb8) -> Base {
    if luminance(center) > MIDDLE {
        Base::Light
    } else {
        Base::Dark
    }
}

/// The contrast an accent needs against the surface it is drawn on.
const ACCENT_CONTRAST: f32 = 3.;

/// Returns `accent` moved toward black (on a light base) or white (on a dark base) one step at
/// a time until it has [`ACCENT_CONTRAST`] against `surface`; as it is when it already does.
pub(crate) fn readable(accent: Rgb8, surface: Rgb8, base: Base) -> Rgb8 {
    let toward = |value: u8, step: u32| {
        let value = u32::from(value);
        let moved = match base {
            Base::Light => value * (32 - step) / 32,
            Base::Dark => value + (255 - value) * step / 32,
        };
        u8::try_from(moved).unwrap_or(u8::MAX)
    };
    (0..=32_u32)
        .map(|step| {
            Rgb8::new(
                toward(accent.r, step),
                toward(accent.g, step),
                toward(accent.b, step),
            )
        })
        .find(|candidate| contrast(*candidate, surface) >= ACCENT_CONTRAST)
        .unwrap_or(accent)
}

/// The most bytes a theme file may have.
pub(crate) const MAX_THEME_BYTES: usize = 16 * 1024;
/// Why the themes folder, or one file in it, was not used.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LoadError {
    /// The folder could not be listed, or an entry in it could not be read.
    #[error("the folder could not be listed: {0}")]
    Listing(std::io::Error),
    /// The folder holds more theme files than are read.
    #[error("more than {MAX_THEME_FILES} theme files; the rest were skipped")]
    TooMany,
    /// The entry is a folder, a device or another thing that is not a plain file.
    #[error("skipped, not a plain file")]
    NotAFile,
    /// The file could not be read.
    #[error("skipped, could not be read: {0}")]
    Io(#[from] std::io::Error),
    /// The file was read and refused.
    #[error("skipped, {0}")]
    Refused(#[from] ThemeError),
}

/// Returns the paths of the theme files in `dir`: the first [`MAX_THEME_FILES`] it lists whose
/// extension is `toml` in any case, in name order, and why any entry was passed over.
fn theme_files(dir: &Path) -> (Vec<PathBuf>, Vec<(PathBuf, LoadError)>) {
    let mut refused = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Vec::new(), refused);
        }
        Err(error) => {
            return (
                Vec::new(),
                vec![(dir.to_path_buf(), LoadError::Listing(error))],
            );
        }
    };
    let mut paths = Vec::with_capacity(MAX_THEME_FILES);
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(error) => {
                refused.push((dir.to_path_buf(), LoadError::Listing(error)));
                continue;
            }
        };
        let theme = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("toml"));
        if !theme {
            continue;
        }
        if paths.len() == MAX_THEME_FILES {
            refused.push((dir.to_path_buf(), LoadError::TooMany));
            break;
        }
        paths.push(path);
    }
    paths.sort();
    (paths, refused)
}

/// Returns the user themes in `dir` from [`theme_files`], and each file or folder problem
/// skipped with why; a missing folder gives none.
pub(crate) fn load_user_themes(dir: &Path) -> (Vec<Theme>, Vec<(PathBuf, LoadError)>) {
    let (paths, mut refused) = theme_files(dir);
    let mut themes = Vec::with_capacity(paths.len());
    let mut taken = built_in();
    for path in paths {
        match read_capped(&path)
            .and_then(|bytes| parse_theme(&bytes, &taken).map_err(LoadError::from))
        {
            Ok(theme) => {
                taken.push(theme.clone());
                themes.push(theme);
            }
            Err(error) => refused.push((path, error)),
        }
    }
    (themes, refused)
}

/// Returns the bytes of the plain file at `path`, reading at most one byte past
/// [`MAX_THEME_BYTES`] so a huge file is never read whole.
///
/// # Errors
///
/// [`LoadError::NotAFile`] when `path` is not a plain file, so a pipe or a device is never
/// opened, and [`LoadError::Io`] when it cannot be read.
fn read_capped(path: &Path) -> Result<Vec<u8>, LoadError> {
    use std::io::Read as _;
    if !std::fs::metadata(path)?.is_file() {
        return Err(LoadError::NotAFile);
    }
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAX_THEME_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    std::fs::File::open(path)?
        .take(limit)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The most theme files read from the folder.
pub(crate) const MAX_THEME_FILES: usize = 32;
/// The most characters a theme's name may have, so it fits the theme select.
pub(crate) const MAX_NAME_CHARS: usize = 32;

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
    /// Another theme already has this name.
    #[error("a theme named `{}` already exists", .0.escape_debug())]
    DuplicateName(String),
    /// The name is empty once spaces around it are trimmed.
    #[error("the name is empty")]
    EmptyName,
    /// The name has more than [`MAX_NAME_CHARS`] characters.
    #[error("the name is longer than {MAX_NAME_CHARS} characters")]
    LongName,
    /// The name holds a character that is not a letter, a digit, a space or punctuation, such
    /// as a control or an invisible formatting character.
    #[error("the name holds the character {}", .0.escape_unicode())]
    NameCharacter(char),
}

/// Returns `name` trimmed when it is fit to list: not empty, at most [`MAX_NAME_CHARS`]
/// characters, and only letters, digits, spaces and ASCII punctuation.
///
/// # Errors
///
/// [`ThemeError::EmptyName`], [`ThemeError::LongName`] or [`ThemeError::NameCharacter`].
fn checked_name(name: &str) -> Result<&str, ThemeError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ThemeError::EmptyName);
    }
    if name.chars().nth(MAX_NAME_CHARS).is_some() {
        return Err(ThemeError::LongName);
    }
    let fit = |c: char| c.is_alphanumeric() || c == ' ' || c.is_ascii_punctuation();
    name.chars()
        .find(|c| !fit(*c))
        .map_or(Ok(name), |c| Err(ThemeError::NameCharacter(c)))
}

/// A theme: its name and palette.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Theme {
    /// The name the Settings tab lists.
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
}

/// Returns the built-in themes, "Dark" then "Light".
pub(crate) fn built_in() -> Vec<Theme> {
    vec![
        Theme {
            name: "Dark".into(),
            palette: DARK,
        },
        Theme {
            name: "Light".into(),
            palette: LIGHT,
        },
    ]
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
    let name = checked_name(name)?;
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
    palette.base = base_of(colour::from_rgba(palette.center));
    palette.frame = match palette.base {
        Base::Dark => StageFrame::Edge,
        Base::Light => StageFrame::Inset,
    };
    if taken
        .iter()
        .any(|theme| theme.name.eq_ignore_ascii_case(name))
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

    /// The text and surface pairs the views draw, each needing 4.5:1.
    fn text_pairs(palette: &Palette) -> Vec<(&'static str, Rgba, Rgba)> {
        let mut pairs = Vec::new();
        for (surface_name, surface) in [
            ("center", palette.center),
            ("panel", palette.panel),
            ("elevated", palette.elevated),
            ("selected", palette.selected),
            ("field", palette.field),
        ] {
            pairs.push((surface_name, palette.text, surface));
            pairs.push((surface_name, palette.text_2, surface));
        }
        for surface in [palette.center, palette.panel, palette.elevated] {
            pairs.push(("text_3", palette.text_3, surface));
            pairs.push(("warn", palette.warn, surface));
            pairs.push(("red", palette.red, surface));
        }
        pairs.push(("on_primary", palette.on_primary, palette.primary));
        pairs
    }

    /// Checks every text pair at 4.5:1 and every control boundary and the default accent at
    /// 3:1, in each built-in theme.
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
            for surface in [palette.center, palette.panel, palette.field] {
                let ratio = contrast(
                    colour::from_rgba(palette.control),
                    colour::from_rgba(surface),
                );
                assert!(ratio >= 3., "{} control: {ratio}", theme.name);
                let accent = contrast(
                    colour::from_rgba(palette.accent),
                    colour::from_rgba(surface),
                );
                assert!(accent >= 3., "{} accent: {accent}", theme.name);
            }
        }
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
        assert_eq!(names, ["Dark", "Light"]);
        for (id, theme) in themes.iter() {
            assert_eq!(themes.get(id), Some(theme));
        }
    }

    /// Checks the readable accent: yellow darkened on white until 3:1, orange kept on black,
    /// and dark blue lifted on black.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn accents_are_kept_readable() {
        let white = Rgb8::new(255, 255, 255);
        let black = Rgb8::new(0, 0, 0);
        assert_eq!(
            readable(Rgb8::new(255, 210, 59), white, Base::Light),
            Rgb8::new(175, 144, 40)
        );
        assert_eq!(
            readable(Rgb8::new(255, 122, 26), black, Base::Dark),
            Rgb8::new(255, 122, 26)
        );
        assert_eq!(
            readable(Rgb8::new(0, 0, 120), black, Base::Dark),
            Rgb8::new(87, 87, 166)
        );
    }

    /// Returns a new empty folder under the system's temporary folder for test `test`.
    ///
    /// # Panics
    ///
    /// When the folder cannot be made.
    fn scratch(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurion-themes-{test}-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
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
        let dir = scratch("cap");
        for index in 0..33 {
            let text = format!("name = \"T{index:02}\"\nbase = \"dark\"\n");
            std::fs::write(dir.join(format!("t{index:02}.toml")), text).unwrap();
        }
        std::fs::write(dir.join("notes.txt"), "not a theme").unwrap();
        let (themes, refused) = load_user_themes(&dir);
        assert_eq!(themes.len(), 32);
        assert_eq!(themes[0].name, "T00");
        assert_eq!(refused.len(), 1);
        assert!(matches!(refused[0], (_, LoadError::TooMany)));
        let small = scratch("kinds");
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
        assert!(matches!(passed[0], (_, LoadError::NotAFile)));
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
        let dir = scratch("listing");
        let (none, quiet) = load_user_themes(&dir.join("missing"));
        assert!(none.is_empty() && quiet.is_empty());
        let file = dir.join("themes");
        std::fs::write(&file, "a file").unwrap();
        let (themes, refused) = load_user_themes(&file);
        assert_eq!(themes, Vec::new());
        assert_eq!(refused.len(), 1);
        assert!(matches!(refused[0], (_, LoadError::Listing(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Checks theme names: trimmed, and refused when empty, too long or holding an odd character.
    ///
    /// The odd characters tried are a newline and an invisible zero-width space; a refusal
    /// that quotes the file escapes what it quotes.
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
        assert_eq!(named("   "), Err(ThemeError::EmptyName));
        assert_eq!(named(&"a".repeat(33)), Err(ThemeError::LongName));
        assert_eq!(named(&"a".repeat(32)).unwrap().name.len(), 32);
        assert_eq!(named("Two\\nlines"), Err(ThemeError::NameCharacter('\n')));
        assert_eq!(
            named("Zero\u{200B}width"),
            Err(ThemeError::NameCharacter('\u{200B}'))
        );
        assert_eq!(
            ThemeError::UnknownField("a\u{1b}[2J".to_owned()).to_string(),
            "unknown field `a\\u{1b}[2J`"
        );
    }

    /// Checks that a theme file can set every colour field of the palette, each to itself.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_field_is_reachable_from_a_theme() {
        assert_eq!(FIELD_NAMES.len(), 20);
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

    /// Checks that a theme is light or dark by its centre, not by the `base` it starts from: a
    /// dark base with a white centre keeps its accent readable on white, and frames its stage.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_centre_decides_light_or_dark() {
        let white = parse_theme(
            b"name = \"Paper\"\nbase = \"dark\"\ncenter = \"#FFFFFF\"\n",
            &built_in(),
        )
        .unwrap()
        .palette;
        assert_eq!(white.base, Base::Light);
        assert_eq!(white.frame, StageFrame::Inset);
        let orange = Rgb8::new(255, 122, 26);
        let surface = Rgb8::new(255, 255, 255);
        assert!(contrast(readable(orange, surface, white.base), surface) >= 3.);
        let ink = parse_theme(
            b"name = \"Ink\"\nbase = \"light\"\ncenter = \"#101010\"\n",
            &built_in(),
        )
        .unwrap()
        .palette;
        assert_eq!(ink.base, Base::Dark);
        assert_eq!(ink.frame, StageFrame::Edge);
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
