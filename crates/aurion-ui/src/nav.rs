//! The sidebar's navigation entries as one table: each entry's name, icon and place. Their
//! shortcuts are in [`crate::actions`].

use gpui_kit::assets::IconName;

/// A navigation entry of the sidebar.
///
/// [`strum::VariantArray::VARIANTS`] gives them in the order the dock shows them and their
/// shortcuts number them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::VariantArray)]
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
}

#[cfg(test)]
mod tests {
    use strum::VariantArray as _;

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
    }
}
