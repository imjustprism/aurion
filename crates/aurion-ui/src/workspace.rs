//! The workspace's own model, kept apart from the views so it can be tested: the open tabs with
//! their back and forward history, and the rows of the devices tree.

use std::collections::HashSet;

use aurion_core::EffectKind;
use aurion_core::VariantArray as _;
use aurion_proto::{Device, DeviceId, DeviceList, Status};

use crate::model::Pick;

/// What a tab in the centre shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Doc {
    /// The stage with `All lights` or one device.
    Lights(Pick),
    /// Every effect, each with a live preview.
    Effects,
    /// One effect's live preview.
    Effect(EffectKind),
    /// The layout canvas.
    Layout,
    /// The settings.
    Settings,
}

impl Doc {
    /// Returns whether the tab can be closed: every tab but `All lights`.
    pub(crate) const fn closable(self) -> bool {
        !matches!(self, Self::Lights(Pick::All))
    }
}

/// The open tabs, the active one, and the history the back and forward buttons walk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tabs {
    /// The open tabs, left to right; `All lights` is always first.
    docs: Vec<Doc>,
    /// The active tab's index into `docs`.
    active: usize,
    /// Tabs shown before the active one, most recent last.
    back: Vec<Doc>,
    /// Tabs left by going back, most recent last.
    forward: Vec<Doc>,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            docs: vec![Doc::Lights(Pick::All)],
            active: 0,
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}

impl Tabs {
    /// Returns the open tabs, left to right.
    pub(crate) fn docs(&self) -> &[Doc] {
        &self.docs
    }

    /// Returns the active tab.
    pub(crate) fn active(&self) -> Doc {
        self.docs
            .get(self.active)
            .copied()
            .unwrap_or(Doc::Lights(Pick::All))
    }

    /// Shows `doc` without touching the history: focuses its tab, or opens one at the end.
    fn show(&mut self, doc: Doc) {
        if let Some(at) = self.docs.iter().position(|open| *open == doc) {
            self.active = at;
        } else {
            self.docs.push(doc);
            self.active = self.docs.len().saturating_sub(1);
        }
    }

    /// Opens or focuses `doc`, remembering the tab left so the back button returns to it.
    pub(crate) fn open(&mut self, doc: Doc) {
        let left = self.active();
        if left == doc {
            return;
        }
        self.back.push(left);
        self.forward.clear();
        self.show(doc);
    }

    /// Closes tab `index` unless it is `All lights`, and forgets it in the history.
    pub(crate) fn close(&mut self, index: usize) {
        let Some(doc) = self.docs.get(index).copied().filter(|doc| doc.closable()) else {
            return;
        };
        self.docs.remove(index);
        self.back.retain(|seen| *seen != doc);
        self.forward.retain(|seen| *seen != doc);
        if self.active >= index {
            self.active = self.active.saturating_sub(1);
        }
    }

    /// Goes back to the tab shown before; returns whether there was one.
    pub(crate) fn go_back(&mut self) -> bool {
        let Some(doc) = self.back.pop() else {
            return false;
        };
        self.forward.push(self.active());
        self.show(doc);
        true
    }

    /// Goes forward again after going back; returns whether there was a tab to go to.
    pub(crate) fn go_forward(&mut self) -> bool {
        let Some(doc) = self.forward.pop() else {
            return false;
        };
        self.back.push(self.active());
        self.show(doc);
        true
    }
}

/// Returns whether anything `doc` shows moves: an effect tab whose effect animates, the effects
/// page, or a stage or the layout with a ready device on it whose effect animates.
pub(crate) fn moving(list: &DeviceList, doc: Doc) -> bool {
    let animated = |device: &Device| {
        device.status() == Status::Ready
            && device
                .lighting()
                .is_some_and(|lighting| lighting.effect.animates())
    };
    match doc {
        Doc::Effect(effect) => effect.animates(),
        Doc::Effects => EffectKind::VARIANTS.iter().any(|effect| effect.animates()),
        Doc::Layout | Doc::Lights(Pick::All) => list.devices().iter().any(animated),
        Doc::Lights(Pick::Device(id)) => list.get(id).is_some_and(animated),
        Doc::Settings => false,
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

    /// Checks opening, focusing and closing tabs: a second open focuses, `All lights` never
    /// closes, and closing the active tab moves to its left.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn tabs_open_focus_and_close() {
        let hub = Doc::Lights(Pick::Device(DeviceId::new(1)));
        let mut tabs = Tabs::default();
        tabs.open(hub);
        tabs.open(Doc::Layout);
        tabs.open(hub);
        assert_eq!(tabs.docs(), &[Doc::Lights(Pick::All), hub, Doc::Layout]);
        assert_eq!(tabs.active(), hub);
        tabs.close(0);
        assert_eq!(tabs.docs().len(), 3);
        tabs.close(1);
        assert_eq!(tabs.docs(), &[Doc::Lights(Pick::All), Doc::Layout]);
        assert_eq!(tabs.active(), Doc::Lights(Pick::All));
    }

    /// Checks that back and forward walk the tabs shown, and a new open clears forward.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn history_walks_back_and_forward() {
        let mut tabs = Tabs::default();
        tabs.open(Doc::Layout);
        tabs.open(Doc::Settings);
        assert!(tabs.go_back());
        assert_eq!(tabs.active(), Doc::Layout);
        assert!(tabs.go_back());
        assert_eq!(tabs.active(), Doc::Lights(Pick::All));
        assert!(!tabs.go_back());
        assert!(tabs.go_forward());
        assert_eq!(tabs.active(), Doc::Layout);
        tabs.open(Doc::Effect(EffectKind::Wave));
        assert!(!tabs.go_forward());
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

    /// Checks what moves: a solid effect's tab does not, a wave's does; one device's stage
    /// moves with that device alone; settings never.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_what_animates_on_screen_moves() {
        let mut list = crate::sample::devices().unwrap();
        assert!(!moving(&list, Doc::Effect(EffectKind::Solid)));
        assert!(moving(&list, Doc::Effect(EffectKind::Wave)));
        assert!(moving(&list, Doc::Lights(Pick::All)));
        assert!(!moving(&list, Doc::Lights(Pick::Device(DeviceId::new(2)))));
        if let Some(lighting) = list.get_mut(DeviceId::new(1)).unwrap().lighting_mut() {
            lighting.effect = EffectKind::Solid;
        }
        assert!(!moving(&list, Doc::Lights(Pick::Device(DeviceId::new(1)))));
        assert!(!moving(&list, Doc::Layout));
        assert!(!moving(&list, Doc::Settings));
    }
}
