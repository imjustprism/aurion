//! Themes as data: every colour token as a field of one [`Palette`], the built-in "Dark" and
//! "Light" palettes, the user theme file format, and the accent made readable on a surface.
//!
//! The active palette is a GPUI global set by the app; views read colours only through
//! [`pal`]. A user theme is a TOML file with a `name`, a `base` (`"dark"` or `"light"`) and
//! any subset of the colour fields as `#RRGGBB`; fields it leaves out come from the base.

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

/// Every colour token of a theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Palette {
    /// The palette the theme starts from, which decides how the accent is kept readable.
    pub(crate) base: Base,
    /// How the stage sits in the centre.
    pub(crate) frame: StageFrame,
    /// The workspace centre behind the tabs' bodies.
    pub(crate) center: Rgba,
    /// Docks, the tab bar, the status bar and the titlebar.
    pub(crate) panel: Rgba,
    /// The stage, dark in every theme because LEDs are judged on black.
    pub(crate) stage: Rgba,
    /// A row, tab or button under the pointer.
    pub(crate) elevated: Rgba,
    /// The selected row or tab, and a pressed control.
    pub(crate) selected: Rgba,
    /// The fill of an input.
    pub(crate) field: Rgba,
    /// Region dividers.
    pub(crate) border: Rgba,
    /// Dividers inside a dock, and tree indent guides.
    pub(crate) border_soft: Rgba,
    /// Control outlines and hovered outlines.
    pub(crate) border_strong: Rgba,
    /// The 3:1 boundary of an input or switch.
    pub(crate) control: Rgba,
    /// Names, titles, values.
    pub(crate) text: Rgba,
    /// Secondary text.
    pub(crate) text_2: Rgba,
    /// Headings and details.
    pub(crate) text_3: Rgba,
    /// Disabled text.
    pub(crate) text_off: Rgba,
    /// Something that works.
    pub(crate) ok: Rgba,
    /// "Needs setup".
    pub(crate) warn: Rgba,
    /// An entry out of range.
    pub(crate) red: Rgba,
    /// The primary button's fill.
    pub(crate) primary: Rgba,
    /// The primary button's text.
    pub(crate) on_primary: Rgba,
    /// The accent when nothing is lit.
    pub(crate) accent: Rgba,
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
    let linear = |value: u8| {
        let value = f32::from(value) / 255.;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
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

/// Returns `colour` as 8-bit channels.
pub(crate) fn rgb8(colour: Rgba) -> Rgb8 {
    colour::from_rgba(colour)
}

/// The most bytes a theme file may have.
pub(crate) const MAX_THEME_BYTES: usize = 16 * 1024;
/// Why a theme file could not be used: it could not be read, or it was refused.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LoadError {
    /// The file could not be read.
    #[error("could not be read: {0}")]
    Io(#[from] std::io::Error),
    /// The file was read and refused.
    #[error("{0}")]
    Refused(#[from] ThemeError),
}

/// Returns the user themes in `dir`, at most [`MAX_THEME_FILES`] `.toml` files in name order,
/// and each file skipped with why; a missing folder gives none.
pub(crate) fn load_user_themes(
    dir: &std::path::Path,
) -> (Vec<Theme>, Vec<(std::path::PathBuf, LoadError)>) {
    let mut themes = Vec::new();
    let mut refused = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (themes, refused);
    };
    let mut paths: Vec<std::path::PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
        })
        .collect();
    paths.sort();
    paths.truncate(MAX_THEME_FILES);
    let mut taken = built_in();
    for path in paths {
        match read_capped(&path)
            .map_err(LoadError::from)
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

/// Returns the bytes of the file at `path`, reading at most one byte past [`MAX_THEME_BYTES`]
/// so a huge file is never read whole.
///
/// # Errors
///
/// The error opening or reading the file.
fn read_capped(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read as _;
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
    #[error("not a theme: {0}")]
    Parse(String),
    /// The file names a field no theme has.
    #[error("unknown field `{0}`")]
    UnknownField(String),
    /// A colour field is not `#RRGGBB`.
    #[error("field `{0}` is not a colour as #RRGGBB")]
    BadColour(String),
    /// Another theme already has this name.
    #[error("a theme named `{0}` already exists")]
    DuplicateName(String),
}

/// Returns the colour field of `palette` named `name`, for setting it, or `None` when no
/// field has that name.
fn field_mut<'a>(palette: &'a mut Palette, name: &str) -> Option<&'a mut Rgba> {
    Some(match name {
        "center" => &mut palette.center,
        "panel" => &mut palette.panel,
        "stage" => &mut palette.stage,
        "elevated" => &mut palette.elevated,
        "selected" => &mut palette.selected,
        "field" => &mut palette.field,
        "border" => &mut palette.border,
        "border_soft" => &mut palette.border_soft,
        "border_strong" => &mut palette.border_strong,
        "control" => &mut palette.control,
        "text" => &mut palette.text,
        "text_2" => &mut palette.text_2,
        "text_3" => &mut palette.text_3,
        "text_off" => &mut palette.text_off,
        "ok" => &mut palette.ok,
        "warn" => &mut palette.warn,
        "red" => &mut palette.red,
        "primary" => &mut palette.primary,
        "on_primary" => &mut palette.on_primary,
        "accent" => &mut palette.accent,
        _ => return None,
    })
}

/// A theme: its name and palette.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Theme {
    /// The name the Settings tab lists.
    pub(crate) name: SharedString,
    /// The colours.
    pub(crate) palette: Palette,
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
                let ratio = contrast(rgb8(text), rgb8(surface));
                assert!(ratio >= 4.5, "{} {name}: {ratio}", theme.name);
            }
            for surface in [palette.center, palette.panel, palette.field] {
                let ratio = contrast(rgb8(palette.control), rgb8(surface));
                assert!(ratio >= 3., "{} control: {ratio}", theme.name);
                let accent = contrast(rgb8(palette.accent), rgb8(surface));
                assert!(accent >= 3., "{} accent: {accent}", theme.name);
            }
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
        assert_eq!(rgb8(theme.palette.center), Rgb8::new(0x22, 0x25, 0x2B));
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
