//! The Lucide icons the app draws, and the asset source that serves them: the component
//! bundle plus the few icons the app adds to it, every one drawn with a 1.5 stroke.
//!
//! Lucide draws on a 24 unit grid with a 2 unit stroke, which at 16 px is a 1.33 px line that
//! falls between device pixels and reads grey and heavy. A 1.5 unit stroke is exactly 1 px at
//! 16 px and stays light at 14 px.
//!
//! The icons seen most (the navigation, the titlebar and footer strips, the page header) are
//! drawn for Aurion on a 16 unit grid instead ([`DRAWN`]): shown at 16 px, a unit is a pixel,
//! straight lines sit on pixel centres, and the 1.2 px stroke stays crisp with fewer details
//! than Lucide's. Each is served under the name of the Lucide icon it stands for, so
//! [`IconName`] stays the one table of icons.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, IconName, icon_assets};
use gpui_kit::component::Icon;
use gpui_kit::{AssetSource, Pixels, SharedString, Styled as _};

icon_assets!(
    Added,
    [
        LayoutGrid,
        PanelsTopLeft,
        Fan,
        CircuitBoard,
        Gpu,
        Save,
        Pencil,
        Trash,
        RotateCcw
    ]
);

/// The icons drawn for Aurion on a 16 unit grid with a 1.2 unit stroke, served in place of
/// the Lucide icon each is named for.
const DRAWN: [(IconName, &[u8]); 10] = [
    (
        IconName::Search,
        include_bytes!("../assets/icons/search.svg"),
    ),
    (
        IconName::PanelLeft,
        include_bytes!("../assets/icons/panel-left.svg"),
    ),
    (
        IconName::PanelRight,
        include_bytes!("../assets/icons/panel-right.svg"),
    ),
    (
        IconName::LayoutGrid,
        include_bytes!("../assets/icons/layout-grid.svg"),
    ),
    (
        IconName::PanelsTopLeft,
        include_bytes!("../assets/icons/panels-top-left.svg"),
    ),
    (IconName::Sun, include_bytes!("../assets/icons/sun.svg")),
    (
        IconName::Settings,
        include_bytes!("../assets/icons/settings.svg"),
    ),
    (
        IconName::Contrast,
        include_bytes!("../assets/icons/contrast.svg"),
    ),
    (IconName::Info, include_bytes!("../assets/icons/info.svg")),
    (IconName::Pause, include_bytes!("../assets/icons/pause.svg")),
];

/// Returns the icon drawn for Aurion at asset `path`, if one is.
fn drawn(path: &str) -> Option<&'static [u8]> {
    DRAWN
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

/// The app's asset source: the icons it adds, then the component bundle.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        if let Some(svg) = drawn(path) {
            return Ok(Some(Cow::Borrowed(svg)));
        }
        let bytes = match Added.load(path)? {
            Some(bytes) => Some(bytes),
            None => Assets.load(path)?,
        };
        Ok(bytes.map(thinned))
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut names = Added.list(path)?;
        names.extend(Assets.list(path)?);
        Ok(names)
    }
}

/// Returns the Lucide icon `name` at `size`, in its parent's text colour.
pub(crate) fn icon(name: IconName, size: Pixels) -> Icon {
    Icon::default().path(name.path()).size(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that an added icon and a bundled one both load, and an unknown path does not.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn added_and_bundled_icons_load() {
        let loads = |name: IconName| Icons.load(&name.path()).unwrap().is_some();
        assert!(loads(IconName::PanelsTopLeft));
        assert!(loads(IconName::Sun));
        assert!(!matches!(Icons.load("icons/not-an-icon.svg"), Ok(Some(_))));
    }

    /// Checks that the icons drawn for Aurion are served on their 16 unit grid in place of
    /// Lucide's, the contrast one among them though the bundle lacks it, and a Lucide one
    /// still on its own.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn drawn_icons_replace_lucide() {
        let text = |name: IconName| {
            let svg = Icons.load(&name.path()).unwrap().unwrap();
            String::from_utf8(svg.into_owned()).unwrap()
        };
        assert!(text(IconName::Search).contains(r#"viewBox="0 0 16 16""#));
        assert!(text(IconName::Contrast).contains(r#"stroke-width="1.2""#));
        assert!(text(IconName::Copy).contains(r#"viewBox="0 0 24 24""#));
        assert_eq!(drawn("icons/search.svg"), drawn(&IconName::Search.path()));
    }

    /// Checks that icons are served with the thin stroke and nothing else changes.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn icons_are_drawn_thin() {
        let svg = Icons.load(&IconName::Close.path()).unwrap().unwrap();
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
