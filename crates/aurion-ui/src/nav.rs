//! The navigation entries as one table: each entry's name and icon.
//!
//! Their shortcuts are in [`crate::actions`]. The sidebar shows every one but the layout,
//! which its shortcut and the command palette reach.

use gpui_kit::assets::IconName;

/// A navigation entry.
///
/// [`strum::VariantArray::VARIANTS`] gives them in the order their shortcuts number them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::VariantArray)]
pub(crate) enum Nav {
    /// Every light, and each device and its units below it in the sidebar.
    Lights,
    /// The effects.
    Effects,
    /// The saved profiles.
    Profiles,
    /// The devices' places on the layout canvas.
    Layout,
}

impl Nav {
    /// Returns the entry's name and icon.
    const fn facts(self) -> (&'static str, IconName) {
        match self {
            Self::Lights => ("All lights", IconName::Lightbulb),
            Self::Effects => ("Effects", IconName::WavesHorizontal),
            Self::Profiles => ("Profiles", IconName::Layers),
            Self::Layout => ("Layout", IconName::LayoutGrid),
        }
    }

    /// Returns where the sidebar shows the entry.
    pub(crate) const fn place(self) -> Place {
        match self {
            Self::Lights => Place::Lights,
            Self::Effects | Self::Profiles => Place::Row,
            Self::Layout => Place::Keys,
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

/// Where the sidebar shows a navigation entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// At the head of the lights, as All lights.
    Lights,
    /// As a row of its own under the lights.
    Row,
    /// Not at all: its shortcut and the command palette reach it.
    Keys,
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
        assert_eq!(names, ["All lights", "Effects", "Profiles", "Layout"]);
        let rows: Vec<&str> = Nav::VARIANTS
            .iter()
            .filter(|nav| nav.place() == Place::Row)
            .map(|nav| nav.name())
            .collect();
        assert_eq!(rows, ["Effects", "Profiles"]);
    }
}
