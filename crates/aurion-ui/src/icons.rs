//! The icons the app draws, and the asset source that serves them.
//!
//! Every icon the app shows is a Lucide icon (ISC licence, `assets/icons/LICENSE`), its file
//! kept as Lucide publishes it on its 24 unit grid and drawn with a 1.5 unit stroke in place of
//! Lucide's 2 ([`thinned`]), at 16 px. Each is served under its [`IconName`]'s path, so that
//! enum stays the one table of icons; an icon a component draws by itself comes from the
//! component bundle, thinned the same way. The app's mark is one file, [`MARK`], so replacing
//! it is one file change.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, IconName};
use gpui_kit::component::Icon;
use gpui_kit::{AssetSource, Pixels, SharedString, Styled as _};

/// The Lucide icons the app shows, each under its name.
const LUCIDE: [(IconName, &[u8]); 30] = [
    (
        IconName::ArrowRight,
        include_bytes!("../assets/icons/arrow-right.svg"),
    ),
    (IconName::Check, include_bytes!("../assets/icons/check.svg")),
    (
        IconName::ChevronDown,
        include_bytes!("../assets/icons/chevron-down.svg"),
    ),
    (
        IconName::ChevronRight,
        include_bytes!("../assets/icons/chevron-right.svg"),
    ),
    (
        IconName::CircuitBoard,
        include_bytes!("../assets/icons/circuit-board.svg"),
    ),
    (IconName::Copy, include_bytes!("../assets/icons/copy.svg")),
    (IconName::Fan, include_bytes!("../assets/icons/fan.svg")),
    (IconName::Gpu, include_bytes!("../assets/icons/gpu.svg")),
    (IconName::Info, include_bytes!("../assets/icons/info.svg")),
    (
        IconName::Layers,
        include_bytes!("../assets/icons/layers.svg"),
    ),
    (
        IconName::LayoutGrid,
        include_bytes!("../assets/icons/layout-grid.svg"),
    ),
    (
        IconName::Lightbulb,
        include_bytes!("../assets/icons/lightbulb.svg"),
    ),
    (
        IconName::LogOut,
        include_bytes!("../assets/icons/log-out.svg"),
    ),
    (IconName::Minus, include_bytes!("../assets/icons/minus.svg")),
    (
        IconName::PanelLeft,
        include_bytes!("../assets/icons/panel-left.svg"),
    ),
    (
        IconName::PanelLeftOpen,
        include_bytes!("../assets/icons/panel-left-open.svg"),
    ),
    (
        IconName::Pencil,
        include_bytes!("../assets/icons/pencil.svg"),
    ),
    (IconName::Plus, include_bytes!("../assets/icons/plus.svg")),
    (
        IconName::RefreshCw,
        include_bytes!("../assets/icons/refresh-cw.svg"),
    ),
    (
        IconName::RotateCcw,
        include_bytes!("../assets/icons/rotate-ccw.svg"),
    ),
    (IconName::Save, include_bytes!("../assets/icons/save.svg")),
    (
        IconName::Search,
        include_bytes!("../assets/icons/search.svg"),
    ),
    (
        IconName::Settings,
        include_bytes!("../assets/icons/settings.svg"),
    ),
    (
        IconName::Sparkles,
        include_bytes!("../assets/icons/sparkles.svg"),
    ),
    (
        IconName::Square,
        include_bytes!("../assets/icons/square.svg"),
    ),
    (IconName::Sun, include_bytes!("../assets/icons/sun.svg")),
    (IconName::Trash, include_bytes!("../assets/icons/trash.svg")),
    (
        IconName::Unplug,
        include_bytes!("../assets/icons/unplug.svg"),
    ),
    (IconName::X, include_bytes!("../assets/icons/x.svg")),
    (
        IconName::ZapOff,
        include_bytes!("../assets/icons/zap-off.svg"),
    ),
];

/// The asset path of the app's mark, drawn in the text colour beside its name.
pub(crate) const MARK: &str = "brand/mark.svg";
/// The app's mark, A11: a ring in three arcs, its small master on a 16 unit grid, drawn in
/// `currentColor`.
const MARK_SVG: &[u8] = include_bytes!("../assets/mark.svg");

/// Returns the Lucide file the app serves at asset `path`, if it has one.
fn drawn(path: &str) -> Option<&'static [u8]> {
    LUCIDE
        .iter()
        .find(|(name, _)| name.path() == path)
        .map(|(_, svg)| *svg)
}

/// The stroke every bundled Lucide icon is drawn with.
const LUCIDE_STROKE: &str = "stroke-width=\"2\"";
/// The stroke the app draws them with.
const STROKE: &str = "stroke-width=\"1.5\"";

/// Returns the icon `svg` with [`LUCIDE_STROKE`] drawn as [`STROKE`]; anything else, or bytes
/// that are not text, as it is.
fn thinned(svg: Cow<'static, [u8]>) -> Cow<'static, [u8]> {
    match std::str::from_utf8(&svg) {
        Ok(text) if text.contains(LUCIDE_STROKE) => {
            Cow::Owned(text.replace(LUCIDE_STROKE, STROKE).into_bytes())
        }
        Ok(_) | Err(_) => svg,
    }
}

/// The app's asset source: its Lucide icons and its mark, then the component bundle.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        if let Some(svg) = drawn(path) {
            return Ok(Some(thinned(Cow::Borrowed(svg))));
        }
        if path == MARK {
            return Ok(Some(Cow::Borrowed(MARK_SVG)));
        }
        Ok(Assets.load(path)?.map(thinned))
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut names: Vec<SharedString> = LUCIDE
            .iter()
            .map(|(name, _)| name.path())
            .filter(|drawn| drawn.starts_with(path))
            .collect();
        let bundled: Vec<SharedString> = Assets
            .list(path)?
            .into_iter()
            .filter(|bundled| !names.contains(bundled))
            .collect();
        names.extend(bundled);
        Ok(names)
    }
}

/// Returns the icon `name` at `size`, in its parent's text colour.
pub(crate) fn icon(name: IconName, size: Pixels) -> Icon {
    Icon::default().path(name.path()).size(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a served icon and a bundled one both load, and an unknown path does not.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn served_and_bundled_icons_load() {
        let loads = |name: IconName| Icons.load(&name.path()).unwrap().is_some();
        assert!(loads(IconName::Lightbulb));
        assert!(loads(IconName::Bell));
        assert!(!matches!(Icons.load("icons/not-an-icon.svg"), Ok(Some(_))));
    }

    /// Returns `name`, as `IconName` writes it, in the words of its file: `Settings2` as
    /// `settings-2`.
    fn file_word(name: &str) -> String {
        let mut word = String::new();
        let mut before: Option<char> = None;
        for c in name.chars() {
            let breaks = before.is_some_and(|before| {
                if c.is_ascii_digit() {
                    !before.is_ascii_digit()
                } else {
                    c.is_ascii_uppercase() && !before.is_ascii_uppercase()
                }
            });
            if breaks {
                word.push('-');
            }
            word.push(c.to_ascii_lowercase());
            before = Some(c);
        }
        word
    }

    /// Returns the Rust files under `dir`, this one left out.
    ///
    /// # Panics
    ///
    /// When a folder cannot be listed.
    fn sources(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        let mut folders = vec![dir.to_path_buf()];
        while let Some(at) = folders.pop() {
            for entry in std::fs::read_dir(&at).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && path.file_name().is_some_and(|file| file != "icons.rs")
                {
                    found.push(path);
                }
            }
        }
        found
    }

    /// Checks that every icon the app's code names is drawn, and every drawn file is served.
    ///
    /// The sources outside this file are read for each `IconName::` they name; each must have
    /// a row in [`DRAWN`]; and the files in the icon folder are exactly the rows' files.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_icon_named_is_drawn_and_every_file_served() {
        assert_eq!(file_word("Settings2"), "settings-2");
        assert_eq!(file_word("PanelLeftOpen"), "panel-left-open");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut named = std::collections::BTreeSet::new();
        for path in sources(&root.join("src")) {
            let text = std::fs::read_to_string(&path).unwrap();
            for part in text.split("IconName::").skip(1) {
                let name: String = part
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                named.insert(name);
            }
        }
        let drawn: Vec<String> = LUCIDE
            .iter()
            .map(|(name, _)| name.path().to_string())
            .collect();
        for name in &named {
            let file = format!("icons/{}.svg", file_word(name));
            assert!(drawn.contains(&file), "{name} is named but not drawn");
        }
        let mut files: Vec<String> = std::fs::read_dir(root.join("assets").join("icons"))
            .unwrap()
            .map(|entry| format!("icons/{}", entry.unwrap().file_name().to_string_lossy()))
            .filter(|file| !file.ends_with("LICENSE"))
            .collect();
        files.sort();
        let mut rows = drawn;
        rows.sort();
        assert_eq!(files, rows);
    }

    /// Checks the served set: every file Lucide's, on its 24 unit grid with the 2 unit stroke
    /// the app thins, no name twice, and the mark served from its one file.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_icon_is_lucides() {
        for (index, (name, svg)) in LUCIDE.iter().enumerate() {
            let text = std::str::from_utf8(svg).unwrap();
            assert!(text.contains(r#"viewBox="0 0 24 24""#), "{}", name.path());
            assert!(text.contains(LUCIDE_STROKE), "{}", name.path());
            assert!(
                LUCIDE
                    .iter()
                    .skip(index + 1)
                    .all(|(other, _)| other != name)
            );
        }
        let mark = Icons.load(MARK).unwrap().unwrap();
        assert!(
            std::str::from_utf8(&mark)
                .unwrap()
                .contains(r#"viewBox="0 0 16 16""#)
        );
    }

    /// Checks the app icon the build embeds: an icon file with its 16 px and 256 px images,
    /// named as icon resource 1, the one GPUI loads as the window's icon on Windows.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_app_icon_is_resource_one() {
        let ico: &[u8] = include_bytes!("../assets/aurion.ico");
        assert_eq!(ico.get(..4), Some([0_u8, 0, 1, 0].as_slice()));
        let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
        let sizes: Vec<u8> = (0..count).map(|entry| ico[6 + 16 * entry]).collect();
        assert!(sizes.contains(&16), "{sizes:?}");
        assert!(sizes.contains(&0), "{sizes:?}");
        let rc = include_str!("../assets/aurion.rc");
        assert_eq!(rc.trim(), r#"1 ICON "aurion.ico""#);
    }

    /// Checks that the app's own file is served in place of the bundle's, thinned, and an
    /// icon it has no file for still comes from the bundle.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn served_icons_replace_the_bundles() {
        let text = |name: IconName| {
            let svg = Icons.load(&name.path()).unwrap().unwrap();
            String::from_utf8(svg.into_owned()).unwrap()
        };
        assert!(text(IconName::Search).contains("lucide-static"));
        assert!(text(IconName::Search).contains(STROKE));
        assert!(!text(IconName::Search).contains(LUCIDE_STROKE));
        assert!(!text(IconName::Bell).contains("lucide-static"));
        assert_eq!(drawn("icons/search.svg"), drawn(&IconName::Search.path()));
    }

    /// Checks that a bundled icon is thinned to the 1.5 stroke and nothing else changes.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn icons_are_drawn_thin() {
        let svg = thinned(Assets.load(&IconName::Close.path()).unwrap().unwrap());
        assert_eq!(
            std::str::from_utf8(&svg).unwrap(),
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" "#,
                r#"viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" "#,
                r#"stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-x">"#,
                r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"#,
                "\n"
            )
        );
        let other: Cow<'static, [u8]> = Cow::Borrowed(b"<svg stroke-width=\"1\"/>");
        assert_eq!(&*thinned(other), b"<svg stroke-width=\"1\"/>");
    }
}
