//! The workspace's own model, kept apart from the views so it can be tested: the page the
//! card shows, and the rows of the sidebar's lights.

use std::collections::HashSet;

use aurion_core::EffectKind;
use aurion_proto::{Device, DeviceId, DeviceList, Status};

use crate::model::Pick;
use crate::nav::Nav;

/// The page the centre shows; with the tree's selected row, the one record of where the user
/// is, which the navigation's highlight is read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Doc {
    /// The controls of the lights the sidebar's selected row picks: All lights, one device
    /// or one of its units.
    Lights,
    /// The effects, the one the selected lights run chosen.
    Effects,
    /// The effects, this one chosen.
    Effect(EffectKind),
    /// The saved profiles.
    Profiles,
    /// The layout canvas.
    Layout,
}

/// Where the user is as the preferences keep it: the page, and on the lights' page whose
/// lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    /// The page.
    doc: Doc,
    /// The lights shown on the lights' page; All lights on any other, which
    /// [`Spot::new`] keeps so.
    pick: Pick,
}

impl Spot {
    /// Returns page `doc` with lights `pick` on the lights' page, or All lights on any other,
    /// so a page that shows no lights never keeps a device.
    pub(crate) const fn new(doc: Doc, pick: Pick) -> Self {
        let pick = match doc {
            Doc::Lights => pick,
            Doc::Effects | Doc::Effect(_) | Doc::Profiles | Doc::Layout => Pick::All,
        };
        Self { doc, pick }
    }

    /// Returns the page.
    pub(crate) const fn doc(self) -> Doc {
        self.doc
    }

    /// Returns the lights the page shows.
    pub(crate) const fn pick(self) -> Pick {
        self.pick
    }
}

impl Doc {
    /// Returns the navigation entry the page belongs to, the one its row highlights.
    pub(crate) const fn nav(self) -> Nav {
        match self {
            Self::Lights => Nav::Lights,
            Self::Effects | Self::Effect(_) => Nav::Effects,
            Self::Profiles => Nav::Profiles,
            Self::Layout => Nav::Layout,
        }
    }
}

/// Returns the page navigation entry `nav` shows.
pub(crate) const fn page_of(nav: Nav) -> Doc {
    match nav {
        Nav::Lights => Doc::Lights,
        Nav::Effects => Doc::Effects,
        Nav::Profiles => Doc::Profiles,
        Nav::Layout => Doc::Layout,
    }
}

/// Returns what was said about page `from` once page `to` is shown: kept on the same page,
/// forgotten on another, so it never stands over a page it is not about.
pub(crate) fn kept_on<T>(from: Doc, to: Doc, said: Option<T>) -> Option<T> {
    said.filter(|_| from == to)
}

/// A row of the sidebar's lights.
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

/// Returns the rows of the sidebar's lights for `list`, top to bottom, as the sidebar draws them.
///
/// All lights, then each device with the units of the `expanded` ones under it; a device that
/// is not ready to light shows none, since its units take no lighting yet.
pub(crate) fn rows(list: &DeviceList, expanded: &HashSet<DeviceId>) -> Vec<Row> {
    let mut rows = vec![Row::All];
    for device in list.devices() {
        rows.push(Row::Device(device.id()));
        if units_shown(device, expanded) {
            rows.extend((0..device.zones().len()).map(|index| Row::Zone(device.id(), index)));
        }
    }
    rows
}

/// Returns whether the sidebar shows `device`'s units: while it is `expanded` and ready to
/// light.
pub(crate) fn units_shown(device: &Device, expanded: &HashSet<DeviceId>) -> bool {
    let ready = match device.status() {
        Status::Ready => true,
        Status::NeedsSetup | Status::Unsupported | Status::Faulted(_) => false,
    };
    ready && expanded.contains(&device.id())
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

    /// Checks that only the lights' page keeps a device: any other page keeps All lights.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_the_lights_page_keeps_a_device() {
        let hub = Pick::Device(DeviceId::new(1));
        assert_eq!(Spot::new(Doc::Lights, hub).pick(), hub);
        assert_eq!(Spot::new(Doc::Layout, hub).pick(), Pick::All);
        assert_eq!(
            Spot::new(Doc::Effect(EffectKind::Wave), hub).pick(),
            Pick::All
        );
        assert_eq!(Spot::new(Doc::Layout, hub).doc(), Doc::Layout);
    }

    /// Checks each navigation entry's page, and that the page names the entry back.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn each_entry_shows_its_page() {
        assert_eq!(page_of(Nav::Lights), Doc::Lights);
        assert_eq!(page_of(Nav::Effects), Doc::Effects);
        assert_eq!(page_of(Nav::Profiles), Doc::Profiles);
        assert_eq!(page_of(Nav::Layout), Doc::Layout);
        for nav in <Nav as strum::VariantArray>::VARIANTS {
            assert_eq!(page_of(*nav).nav(), *nav);
        }
    }

    /// Checks that a refusal stays on its own page and is forgotten on another.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_refusal_stays_on_its_page() {
        assert_eq!(
            kept_on(Doc::Layout, Doc::Layout, Some("refused")),
            Some("refused")
        );
        assert_eq!(kept_on(Doc::Layout, Doc::Effects, Some("refused")), None);
        assert_eq!(
            kept_on(
                Doc::Effect(EffectKind::Wave),
                Doc::Effect(EffectKind::Solid),
                Some(1)
            ),
            None
        );
    }

    /// Checks that each page's navigation entry follows from the page alone: the lights under
    /// All lights, an effect's page under Effects.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_page_names_its_navigation_entry() {
        assert_eq!(Doc::Lights.nav(), Nav::Lights);
        assert_eq!(Doc::Profiles.nav(), Nav::Profiles);
        assert_eq!(Doc::Effects.nav(), Nav::Effects);
        assert_eq!(Doc::Effect(EffectKind::Wave).nav(), Nav::Effects);
        assert_eq!(Doc::Layout.nav(), Nav::Layout);
    }

    /// Checks the sidebar's rows: All lights first, units only under an expanded device that
    /// is ready, never under one waiting for counts or lost, and the arrows stop at the ends.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn tree_rows_follow_expansion() {
        let mut list = crate::sample::devices().unwrap();
        let hub = DeviceId::new(1);
        let closed = rows(&list, &HashSet::new());
        assert_eq!(closed.len(), 4);
        assert_eq!(closed[..2], [Row::All, Row::Device(hub)]);
        let board = DeviceId::new(2);
        assert_eq!(rows(&list, &HashSet::from([board])).len(), 4);
        let open = rows(&list, &HashSet::from([hub]));
        assert_eq!(open.get(2), Some(&Row::Zone(hub, 0)));
        assert_eq!(open.len(), 8);
        assert_eq!(step(&open, Row::All, Direction::Up), Row::All);
        assert_eq!(step(&open, Row::All, Direction::Down), Row::Device(hub));
        assert_eq!(
            step(&open, Row::Device(hub), Direction::Down),
            Row::Zone(hub, 0)
        );
        assert_eq!(
            step(&open, Row::Device(DeviceId::new(3)), Direction::Down),
            Row::Device(DeviceId::new(3))
        );
        assert_eq!(Row::Zone(hub, 2).pick(), Pick::Device(hub));
        let faulted = Device::new(
            hub,
            "UNI HUB SL-Infinity".to_owned(),
            "Lian Li".to_owned(),
            aurion_proto::DeviceKind::FanHub,
            aurion_proto::Control::Faulted {
                fault: aurion_proto::Fault::Lost,
                lighting: aurion_proto::Lighting::of(EffectKind::Solid),
            },
        );
        list = DeviceList::new(vec![faulted]).unwrap();
        assert_eq!(
            rows(&list, &HashSet::from([hub])),
            [Row::All, Row::Device(hub)]
        );
    }
}
