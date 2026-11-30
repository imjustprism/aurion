//! The left dock's navigation tabs as one table: each tab's name, icon and place. Their
//! shortcuts are in [`crate::actions`].

use gpui_kit::assets::IconName;
use strum::VariantArray as _;

/// A navigation tab of the left dock.
///
/// [`strum::VariantArray::VARIANTS`] gives them in the order the dock shows them and their
/// shortcuts number them; its `&'static str` is the word the preference file writes for it.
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

impl Nav {
    /// Returns the tab's name, icon and place in the dock.
    const fn facts(self) -> (&'static str, IconName, Place) {
        match self {
            Self::Devices => ("Devices", IconName::LayoutGrid, Place::Top),
            Self::Effects => ("Effects", IconName::Sun, Place::Top),
            Self::Layout => ("Layout", IconName::PanelsTopLeft, Place::Top),
            Self::Settings => ("Settings", IconName::Settings, Place::Bottom),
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

    /// Returns where the tab sits in the dock.
    pub(crate) const fn place(self) -> Place {
        self.facts().2
    }

    /// Returns the tab's position in [`Nav::VARIANTS`], keying its row.
    pub(crate) fn index(self) -> u64 {
        Self::VARIANTS
            .iter()
            .position(|nav| *nav == self)
            .and_then(|index| u64::try_from(index).ok())
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the navigation table: every tab in its order with its name, Settings alone at
    /// the bottom.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_tab_is_listed_in_order() {
        let names: Vec<&str> = Nav::VARIANTS.iter().map(|nav| nav.name()).collect();
        assert_eq!(names, ["Devices", "Effects", "Layout", "Settings"]);
        let bottom: Vec<Nav> = Nav::VARIANTS
            .iter()
            .copied()
            .filter(|nav| nav.place() == Place::Bottom)
            .collect();
        assert_eq!(bottom, [Nav::Settings]);
        assert_eq!(Nav::Layout.index(), 2);
    }
}
