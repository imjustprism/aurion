//! A docked panel's state and its open and close fade, kept as one value.

use std::time::Duration;

use gpui_kit::Pixels;

use crate::app::{Dock, Shown};
use crate::fade::{End, Fade};

impl From<Shown> for End {
    fn from(shown: Shown) -> Self {
        match shown {
            Shown::Open => Self::High,
            Shown::Closed => Self::Low,
        }
    }
}

/// A panel: its kept state and its fade between hidden (the rail, for the left one) and open.
///
/// The two change only together, so the panel never shows one state while its toggle and
/// the preferences say another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Panel {
    /// Whether it shows, and its width.
    dock: Dock,
    /// Its fade toward that state.
    fade: Fade,
}

impl Panel {
    /// Returns a panel resting as `dock` says.
    pub(crate) fn settled(dock: Dock) -> Self {
        Self {
            dock,
            fade: Fade::settled(End::from(dock.shown)),
        }
    }

    /// Returns what the preferences keep of it.
    pub(crate) const fn dock(self) -> Dock {
        self.dock
    }

    /// Returns whether it shows, or is heading to.
    pub(crate) const fn shown(self) -> Shown {
        self.dock.shown
    }

    /// Returns its width while it shows.
    pub(crate) const fn width(self) -> Pixels {
        self.dock.width
    }

    /// Sets its width while it shows.
    pub(crate) const fn set_width(&mut self, width: Pixels) {
        self.dock.width = width;
    }

    /// Shows or hides it at `now`, fading over `length`.
    pub(crate) fn show(&mut self, shown: Shown, now: Duration, length: Duration) {
        self.dock.shown = shown;
        self.fade.turn(End::from(shown), now, length);
    }

    /// Returns how far open it is at `now`, 0 hidden to 1 open, for a fade `length` long.
    pub(crate) fn open(self, now: Duration, length: Duration) -> f32 {
        self.fade.level(now, length)
    }

    /// Returns whether it is still opening or closing at `now`.
    pub(crate) fn moving(self, now: Duration, length: Duration) -> bool {
        self.fade.moving(now, length)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;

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
        let open = Dock {
            shown: Shown::Open,
            width: px(288.),
        };
        let mut panel = Panel::settled(open);
        assert!((panel.open(Duration::ZERO, length) - 1.).abs() < f32::EPSILON);
        panel.show(Shown::Closed, Duration::from_secs(1), length);
        assert_eq!(panel.shown(), Shown::Closed);
        assert!(panel.moving(Duration::from_millis(1080), length));
        assert!(panel.open(Duration::from_secs(2), length).abs() < f32::EPSILON);
        assert_eq!(panel.dock().shown, Shown::Closed);
        let closed = Panel::settled(Dock {
            shown: Shown::Closed,
            ..open
        });
        assert!(closed.open(Duration::ZERO, length).abs() < f32::EPSILON);
        assert!(!closed.moving(Duration::ZERO, length));
    }
}
