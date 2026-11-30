//! The left dock's navigation tabs as one table: each tab's name, icon, shortcut and place,
//! and the app's other shortcut, the one that folds the dock.

use gpui_kit::assets::IconName;

/// A navigation tab of the left dock; its `&'static str` is the word the preference file
/// writes for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::VariantArray, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Nav {
    /// The devices tree.
    Devices,
    /// The effects.
    Effects,
    /// The devices' places on the layout canvas.
    Layout,
    /// The setting groups.
    Settings,
}

/// Where a navigation tab sits in the left dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// Under the fold button, with the other pages.
    Top,
    /// Pinned at the dock's bottom.
    Bottom,
}

/// The modifier every shortcut of the app is held with, as its key caps write it.
const CTRL: &str = "Ctrl+";
/// The shortcut that folds the left dock to its rail and opens it again.
pub(crate) const FOLD_KEYS: &str = "Ctrl+B";

/// Returns the key `keys` presses with [`CTRL`], lower case as GPUI names it.
pub(crate) fn key_of(keys: &str) -> Option<String> {
    keys.strip_prefix(CTRL).map(str::to_lowercase)
}

impl Nav {
    /// Every tab, in the order the dock shows them and their shortcuts number them.
    pub(crate) const ALL: [Self; 4] = [Self::Devices, Self::Effects, Self::Layout, Self::Settings];

    /// Returns the tab's name, icon, shortcut and place in the dock.
    const fn facts(self) -> (&'static str, IconName, &'static str, Place) {
        match self {
            Self::Devices => ("Devices", IconName::LayoutGrid, "Ctrl+1", Place::Top),
            Self::Effects => ("Effects", IconName::Sun, "Ctrl+2", Place::Top),
            Self::Layout => ("Layout", IconName::PanelsTopLeft, "Ctrl+3", Place::Top),
            Self::Settings => ("Settings", IconName::Settings, "Ctrl+4", Place::Bottom),
        }
    }

    /// Returns the tab's name.
    pub(crate) const fn name(self) -> &'static str {
        self.facts().0
    }

    /// Returns the tab's icon, which its page's tab in the centre shows too.
    pub(crate) const fn icon(self) -> IconName {
        self.facts().1
    }

    /// Returns the tab's shortcut, as its key cap writes it.
    pub(crate) const fn keys(self) -> &'static str {
        self.facts().2
    }

    /// Returns where the tab sits in the dock.
    pub(crate) const fn place(self) -> Place {
        self.facts().3
    }

    /// Returns the tab's position in [`Nav::ALL`], keying its row.
    pub(crate) fn index(self) -> u64 {
        Self::ALL
            .iter()
            .position(|nav| *nav == self)
            .and_then(|index| u64::try_from(index).ok())
            .unwrap_or(0)
    }

    /// Returns the tab whose shortcut presses `key` with [`CTRL`].
    pub(crate) fn of_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|nav| key_of(nav.keys()).is_some_and(|own| own == key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the navigation table: each tab sits at its place in [`Nav::ALL`] once, its
    /// shortcut leads back to it, and the fold key is no tab's.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_tab_is_listed_once_with_its_shortcut() {
        let position = |nav: Nav| match nav {
            Nav::Devices => 0,
            Nav::Effects => 1,
            Nav::Layout => 2,
            Nav::Settings => 3,
        };
        for (index, nav) in Nav::ALL.into_iter().enumerate() {
            assert_eq!(position(nav), index);
            assert_eq!(Nav::of_key(&(index + 1).to_string()), Some(nav));
        }
        assert_eq!(Nav::Settings.keys(), "Ctrl+4");
        assert_eq!(key_of(FOLD_KEYS).as_deref(), Some("b"));
        assert_eq!(Nav::of_key("b"), None);
        assert_eq!(Nav::of_key("5"), None);
    }
}
