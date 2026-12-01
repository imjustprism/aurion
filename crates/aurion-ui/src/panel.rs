//! The sidebar's state and its open and close fade, kept as one value.

use std::time::Duration;

use crate::app::Shown;
use crate::fade::{End, Fade};

impl From<Shown> for End {
    fn from(shown: Shown) -> Self {
        match shown {
            Shown::Open => Self::High,
            Shown::Closed => Self::Low,
        }
    }
}

/// The sidebar: its kept state and its fade between folded away and open.
///
/// The two change only together, so the sidebar never shows one state while its toggle and
/// the preferences say another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Panel {
    /// Whether it shows.
    shown: Shown,
    /// Its fade toward that state.
    fade: Fade,
    /// How long the fade takes: the sidebar's fade, or nothing under reduced motion.
    length: Duration,
}

impl Panel {
    /// Returns a panel resting as `shown` says, its fade `length` long.
    pub(crate) fn settled(shown: Shown, length: Duration) -> Self {
        Self {
            shown,
            fade: Fade::settled(End::from(shown)),
            length,
        }
    }

    /// Returns whether it shows, or is heading to.
    pub(crate) const fn shown(self) -> Shown {
        self.shown
    }

    /// Shows or hides it at `now`, fading over its length.
    pub(crate) fn show(&mut self, shown: Shown, now: Duration) {
        self.shown = shown;
        self.fade.turn(End::from(shown), now, self.length);
    }

    /// Returns how far open it is at `now`, 0 hidden to 1 open.
    pub(crate) fn open(self, now: Duration) -> f32 {
        self.fade.level(now, self.length)
    }

    /// Returns whether it is still opening or closing at `now`.
    pub(crate) fn moving(self, now: Duration) -> bool {
        self.fade.moving(now, self.length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a panel's state and fade change together: shown closed it heads for and
    /// reaches hidden, settled from kept preferences it rests where they say.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_panel_moves_with_its_state() {
        let length = Duration::from_millis(160);
        let mut panel = Panel::settled(Shown::Open, length);
        assert!((panel.open(Duration::ZERO) - 1.).abs() < f32::EPSILON);
        panel.show(Shown::Closed, Duration::from_secs(1));
        assert_eq!(panel.shown(), Shown::Closed);
        assert!(panel.moving(Duration::from_millis(1080)));
        assert!(panel.open(Duration::from_secs(2)).abs() < f32::EPSILON);
        let closed = Panel::settled(Shown::Closed, length);
        assert!(closed.open(Duration::ZERO).abs() < f32::EPSILON);
        assert!(!closed.moving(Duration::ZERO));
        let mut skipped = Panel::settled(Shown::Open, Duration::ZERO);
        skipped.show(Shown::Closed, Duration::from_secs(1));
        assert!(skipped.open(Duration::from_secs(1)).abs() < f32::EPSILON);
        assert!(!skipped.moving(Duration::from_secs(1)));
    }
}
