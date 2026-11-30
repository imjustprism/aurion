//! The workspace's own model, kept apart from the views so it can be tested: the page the
//! centre shows, and the rows of the devices tree.

use std::collections::HashSet;

use aurion_core::EffectKind;
use aurion_proto::{DeviceId, DeviceList};

use crate::app::Side;
use crate::model::Pick;
use crate::nav::Nav;

/// The page the centre shows; with the tree's selected row, the one record of where the user
/// is, which the navigation's highlight is read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Doc {
    /// The stage of the lights the tree's selected row picks: All lights or one device.
    Lights,
    /// Every effect, each with a live preview.
    Effects,
    /// One effect's live preview.
    Effect(EffectKind),
    /// The layout canvas.
    Layout,
    /// The settings.
    Settings,
}

/// An action a page's header offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PageAction {
    /// Show the selected lights' facts in the inspector.
    Details,
    /// Reduce the LED animation the page shows.
    Pause,
    /// Open or close the Lighting inspector beside the page.
    Inspector,
}

/// Whether a page has the Lighting inspector beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Inspector {
    /// Beside it, open or closed as the user left it.
    Offered,
    /// Not beside it, whatever its kept state: its controls have nothing to do with the page.
    Hidden,
}

/// Where the user is as the preferences keep it: the page, and on the lights' page whose
/// lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    /// The page.
    pub(crate) doc: Doc,
    /// The lights shown on the lights' page; All lights on any other.
    pub(crate) pick: Pick,
}

impl Doc {
    /// Returns the navigation entry the page belongs to, the one its row highlights.
    pub(crate) const fn nav(self) -> Nav {
        match self {
            Self::Lights => Nav::Devices,
            Self::Effects | Self::Effect(_) => Nav::Effects,
            Self::Layout => Nav::Layout,
            Self::Settings => Nav::Settings,
        }
    }

    /// Returns whether the page has the inspector beside it: every page but Settings.
    pub(crate) const fn inspector(self) -> Inspector {
        match self {
            Self::Lights | Self::Effects | Self::Effect(_) | Self::Layout => Inspector::Offered,
            Self::Settings => Inspector::Hidden,
        }
    }

    /// Returns whether the panel on `side` is beside the page: the left one always, the
    /// inspector as [`Doc::inspector`] says.
    pub(crate) const fn offers(self, side: Side) -> Inspector {
        match side {
            Side::Left => Inspector::Offered,
            Side::Right => self.inspector(),
        }
    }

    /// Returns the actions the page's header offers, left to right: only those that do
    /// something on it.
    ///
    /// Details is about the lights the list selects, so only their stage has it; pause is for
    /// pages that animate LEDs; the inspector's toggle is on every page the inspector is
    /// beside ([`Doc::inspector`]), last, next to it.
    pub(crate) const fn actions(self) -> &'static [PageAction] {
        match self {
            Self::Lights => &[
                PageAction::Details,
                PageAction::Pause,
                PageAction::Inspector,
            ],
            Self::Effects | Self::Effect(_) | Self::Layout => {
                &[PageAction::Pause, PageAction::Inspector]
            }
            Self::Settings => &[],
        }
    }
}

/// A row of the devices tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Row {
    /// The `All lights` root.
    All,
    /// A device.
    Device(DeviceId),
    /// A port or header of a device, by index.
    Zone(DeviceId, usize),
}

impl Row {
    /// Returns what the lighting controls act on when this row is selected.
    pub(crate) const fn pick(self) -> Pick {
        match self {
            Self::All => Pick::All,
            Self::Device(id) | Self::Zone(id, _) => Pick::Device(id),
        }
    }
}

/// Returns the rows of the devices tree for `list`, top to bottom, with the zones of the
/// `expanded` devices under them.
pub(crate) fn rows(list: &DeviceList, expanded: &HashSet<DeviceId>) -> Vec<Row> {
    let mut rows = vec![Row::All];
    for device in list.devices() {
        rows.push(Row::Device(device.id()));
        if expanded.contains(&device.id()) {
            rows.extend((0..device.zones().len()).map(|index| Row::Zone(device.id(), index)));
        }
    }
    rows
}

/// Returns the row one above (`up`) or below the row `at` in `rows`, staying put at the ends;
/// the first row when `at` is not shown.
pub(crate) fn step(rows: &[Row], at: Row, up: Direction) -> Row {
    let index = rows.iter().position(|row| *row == at).unwrap_or(0);
    let next = match up {
        Direction::Up => index.saturating_sub(1),
        Direction::Down => index.saturating_add(1).min(rows.len().saturating_sub(1)),
    };
    rows.get(next).copied().unwrap_or(Row::All)
}

/// A direction along the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Towards the top.
    Up,
    /// Towards the bottom.
    Down,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that each page's navigation entry follows from the page alone: the lights under
    /// Devices, an effect's page under Effects.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_page_names_its_navigation_entry() {
        assert_eq!(Doc::Lights.nav(), Nav::Devices);
        assert_eq!(Doc::Effects.nav(), Nav::Effects);
        assert_eq!(Doc::Effect(EffectKind::Wave).nav(), Nav::Effects);
        assert_eq!(Doc::Layout.nav(), Nav::Layout);
        assert_eq!(Doc::Settings.nav(), Nav::Settings);
    }

    /// Checks each page's header actions: details and pause on the lights, pause where LEDs
    /// animate, the inspector's toggle last wherever the inspector is, and nothing on
    /// Settings, where none does anything.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn pages_offer_only_what_they_use() {
        let lights = [
            PageAction::Details,
            PageAction::Pause,
            PageAction::Inspector,
        ];
        let animated = [PageAction::Pause, PageAction::Inspector];
        assert_eq!(Doc::Lights.actions(), lights);
        assert_eq!(Doc::Effects.actions(), animated);
        assert_eq!(Doc::Effect(EffectKind::Wave).actions(), animated);
        assert_eq!(Doc::Layout.actions(), animated);
        assert_eq!(Doc::Settings.actions(), []);
    }

    /// Checks which panels a page offers: the left one everywhere, the inspector everywhere
    /// but Settings, where its toggle and its shortcut leave it alone.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn settings_offers_the_left_panel_only() {
        assert_eq!(Doc::Settings.offers(Side::Left), Inspector::Offered);
        assert_eq!(Doc::Settings.offers(Side::Right), Inspector::Hidden);
        assert_eq!(Doc::Layout.offers(Side::Right), Inspector::Offered);
    }

    /// Checks which pages have the inspector: every one but Settings.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn settings_alone_hides_the_inspector() {
        assert_eq!(Doc::Settings.inspector(), Inspector::Hidden);
        assert_eq!(Doc::Lights.inspector(), Inspector::Offered);
        assert_eq!(Doc::Effects.inspector(), Inspector::Offered);
        assert_eq!(
            Doc::Effect(EffectKind::Wave).inspector(),
            Inspector::Offered
        );
        assert_eq!(Doc::Layout.inspector(), Inspector::Offered);
    }

    /// Checks the tree's rows: zones show only under an expanded device, and the arrows stop
    /// at the ends.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn tree_rows_follow_expansion() {
        let list = crate::sample::devices().unwrap();
        let hub = DeviceId::new(1);
        let closed = rows(&list, &HashSet::new());
        assert_eq!(closed.len(), 4);
        let open = rows(&list, &HashSet::from([hub]));
        assert_eq!(open.get(2), Some(&Row::Zone(hub, 0)));
        assert_eq!(open.len(), 8);
        assert_eq!(step(&open, Row::All, Direction::Up), Row::All);
        assert_eq!(
            step(&open, Row::Device(hub), Direction::Down),
            Row::Zone(hub, 0)
        );
        assert_eq!(
            step(&open, Row::Device(DeviceId::new(3)), Direction::Down),
            Row::Device(DeviceId::new(3))
        );
        assert_eq!(Row::Zone(hub, 2).pick(), Pick::Device(hub));
    }
}
