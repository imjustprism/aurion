//! The workspace's own model, kept apart from the views so it can be tested: the open tabs with
//! their back and forward history, and the rows of the devices tree.

use std::collections::HashSet;

use aurion_core::EffectKind;
use aurion_proto::{DeviceId, DeviceList};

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

/// The most tabs the back history remembers; older ones are forgotten first.
const HISTORY: usize = 64;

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
    /// Returns the tabs `docs` reopened with `active` shown and no history: `All lights` first,
    /// then each other tab once, in order; `All lights` is shown when `active` is not open.
    pub(crate) fn restored(docs: impl IntoIterator<Item = Doc>, active: Doc) -> Self {
        let mut tabs = Self::default();
        for doc in docs {
            if !tabs.docs.contains(&doc) {
                tabs.docs.push(doc);
            }
        }
        tabs.active = tabs.docs.iter().position(|doc| *doc == active).unwrap_or(0);
        tabs
    }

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
        if self.back.len() > HISTORY {
            self.back.remove(0);
        }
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
        let shown = self.active();
        self.back.dedup();
        while self.back.last() == Some(&shown) {
            self.back.pop();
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

    /// Returns the row the tree selects while `doc` is the active tab: this row when the tab
    /// shows its lights or no lights at all, else the row of the lights the tab shows.
    pub(crate) fn following(self, doc: Doc) -> Self {
        match doc {
            Doc::Lights(Pick::All) => match self.pick() {
                Pick::All => self,
                Pick::Device(_) => Self::All,
            },
            Doc::Lights(Pick::Device(id)) => match self.pick() {
                Pick::Device(shown) if shown == id => self,
                Pick::All | Pick::Device(_) => Self::Device(id),
            },
            Doc::Effects | Doc::Effect(_) | Doc::Layout | Doc::Settings => self,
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

    /// Checks reopened tabs: `All lights` first whatever the list says, each tab once, the
    /// active one shown, and `All lights` shown when the active one is not open.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn tabs_reopen_in_order() {
        let hub = Doc::Lights(Pick::Device(DeviceId::new(1)));
        let saved = [Doc::Layout, hub, Doc::Layout, Doc::Lights(Pick::All)];
        let tabs = Tabs::restored(saved, hub);
        assert_eq!(tabs.docs(), &[Doc::Lights(Pick::All), Doc::Layout, hub]);
        assert_eq!(tabs.active(), hub);
        assert_eq!(tabs.back, Vec::new());
        let lost = Tabs::restored([Doc::Layout], Doc::Settings);
        assert_eq!(lost.active(), Doc::Lights(Pick::All));
    }

    /// Checks closing the active tab: Back then goes to the tab before the one now shown, not
    /// to the one already shown.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn back_after_a_close_moves() {
        let mut tabs = Tabs::default();
        tabs.open(Doc::Layout);
        tabs.open(Doc::Settings);
        tabs.close(2);
        assert_eq!(tabs.active(), Doc::Layout);
        assert!(tabs.go_back());
        assert_eq!(tabs.active(), Doc::Lights(Pick::All));
    }

    /// Checks that the back history keeps only the last 64 tabs left.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn history_is_capped() {
        let mut tabs = Tabs::default();
        for turn in 0..70 {
            tabs.open(if turn % 2 == 0 {
                Doc::Layout
            } else {
                Doc::Settings
            });
        }
        assert_eq!(tabs.back.len(), 64);
        assert_eq!(tabs.back.first(), Some(&Doc::Settings));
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

    /// Checks that the tree follows the active tab: a device's stage selects that device, a
    /// zone of it stays selected, All lights selects its row, and a tab with no lights keeps
    /// the selection.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_tree_follows_the_stage_tab() {
        let (hub, board) = (DeviceId::new(1), DeviceId::new(2));
        let on_hub = Doc::Lights(Pick::Device(hub));
        assert_eq!(Row::All.following(on_hub), Row::Device(hub));
        assert_eq!(Row::Device(board).following(on_hub), Row::Device(hub));
        assert_eq!(Row::Zone(board, 1).following(on_hub), Row::Device(hub));
        assert_eq!(Row::Zone(hub, 2).following(on_hub), Row::Zone(hub, 2));
        assert_eq!(
            Row::Device(board).following(Doc::Lights(Pick::All)),
            Row::All
        );
        assert_eq!(
            Row::Zone(board, 0).following(Doc::Settings),
            Row::Zone(board, 0)
        );
        assert_eq!(Row::All.following(Doc::Layout), Row::All);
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
