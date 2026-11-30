//! The Lucide icons the app draws, and the asset source that serves them: the component
//! bundle plus the few icons the app adds to it, every one drawn with a 1.5 stroke.
//!
//! Lucide draws on a 24 unit grid with a 2 unit stroke, which at 16 px is a 1.33 px line that
//! falls between device pixels and reads grey and heavy. A 1.5 unit stroke is exactly 1 px at
//! 16 px and stays light at 18 px and 14 px.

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
