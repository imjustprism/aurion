//! The sidebar's navigation entries as one table: each entry's name, icon and place. Their
//! shortcuts are in [`crate::actions`].

use gpui_kit::assets::IconName;
use strum::VariantArray as _;

/// A navigation entry of the sidebar.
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
}

impl Nav {
    /// Returns the entry's name and icon.
    const fn facts(self) -> (&'static str, IconName) {
        match self {
            Self::Devices => ("Devices", IconName::LayoutGrid),
            Self::Effects => ("Effects", IconName::Sun),
            Self::Layout => ("Layout", IconName::PanelsTopLeft),
        }
    }

    /// Returns the entry's name.
    pub(crate) const fn name(self) -> &'static str {
        self.facts().0
    }

    /// Returns the entry's icon.
    pub(crate) const fn icon(self) -> IconName {
        self.facts().1
    }

    /// Returns the entry's position in [`Nav::VARIANTS`], keying its row.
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

    /// Checks the navigation table: every entry in its order with its name; Settings is a
    /// window of its own, not an entry.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_tab_is_listed_in_order() {
        let names: Vec<&str> = Nav::VARIANTS.iter().map(|nav| nav.name()).collect();
        assert_eq!(names, ["Devices", "Effects", "Layout"]);
        assert_eq!(Nav::Layout.index(), 2);
    }
}
