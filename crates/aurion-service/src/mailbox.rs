//! The single-slot mailbox between the engine thread and one device's I/O thread.
//!
//! The engine puts the newest frame in; a frame not yet taken is replaced, never queued, so a
//! slow device drops frames and never slows the engine or another device. A stop wins over any
//! frame. The I/O thread says how it ended: device put back, never touched, or not put back.
//! The lock is held only to move a frame in or out, never across a transfer.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aurion_drivers::UnitColours;

/// How long a waiting I/O thread sleeps before it looks again on its own; a frame or a stop
/// wakes it at once.
const IDLE_WAKE: Duration = Duration::from_secs(60);

/// What the I/O thread takes from its mailbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Take {
    /// The newest frame.
    Frame(UnitColours),
    /// The service is stopping: put the device back and end.
    Stop,
}

/// How a device's thread ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    /// The device was put back in its defined state.
    PutBack,
    /// Nothing that changes the device was ever sent, so it needs no putting back.
    Untouched,
    /// The device was changed and could not be put back.
    NotPutBack,
}

/// Where the I/O thread is in its life.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Life {
    /// It starts or shows frames.
    #[default]
    Driving,
    /// It was told to put its device back and end.
    Stopping,
    /// It has ended, as said.
    Ended(Ending),
}

/// What the slot holds.
#[derive(Debug, Default)]
struct Slot {
    /// The newest frame not yet taken.
    frame: Option<UnitColours>,
    /// Where the I/O thread is.
    life: Life,
}

/// One device's mailbox.
#[derive(Debug, Default)]
pub(crate) struct Mailbox {
    /// The slot.
    slot: Mutex<Slot>,
    /// Rung on every change to the slot.
    ring: Condvar,
}

impl Mailbox {
    /// Returns the slot locked; a thread that panicked while holding it left only plain data.
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts `frame` in, replacing a frame not yet taken.
    pub(crate) fn publish(&self, frame: UnitColours) {
        self.slot().frame = Some(frame);
        self.ring.notify_all();
    }

    /// Asks the I/O thread to put its device back and end.
    pub(crate) fn stop(&self) {
        let mut slot = self.slot();
        if slot.life == Life::Driving {
            slot.life = Life::Stopping;
        }
        drop(slot);
        self.ring.notify_all();
    }

    /// Waits for a stop or a frame and takes it; a stop comes first.
    pub(crate) fn take(&self) -> Take {
        let mut slot = self.slot();
        loop {
            if slot.life != Life::Driving {
                return Take::Stop;
            }
            if let Some(frame) = slot.frame.take() {
                return Take::Frame(frame);
            }
            slot = self
                .ring
                .wait_timeout(slot, IDLE_WAKE)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Returns whether a frame waits to be taken, for tests that check none was sent.
    #[cfg(test)]
    pub(crate) fn holds_frame(&self) -> bool {
        self.slot().frame.is_some()
    }

    /// Records how the I/O thread ended; the first word stands.
    pub(crate) fn end(&self, ending: Ending) {
        let mut slot = self.slot();
        if !matches!(slot.life, Life::Ended(_)) {
            slot.life = Life::Ended(ending);
        }
        drop(slot);
        self.ring.notify_all();
    }

    /// Returns whether the I/O thread has ended, however.
    pub(crate) fn ended(&self) -> bool {
        matches!(self.slot().life, Life::Ended(_))
    }

    /// Waits up to `wait` for the I/O thread to end; returns how, or `None` while it runs.
    pub(crate) fn wait_end(&self, wait: Duration) -> Option<Ending> {
        let slot = self.slot();
        let (slot, _) = self
            .ring
            .wait_timeout_while(slot, wait, |slot| !matches!(slot.life, Life::Ended(_)))
            .unwrap_or_else(PoisonError::into_inner);
        match slot.life {
            Life::Ended(ending) => Some(ending),
            Life::Driving | Life::Stopping => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use aurion_core::Rgb8;

    use super::*;

    /// Returns one unit in red `r`, green and blue apart.
    ///
    /// # Panics
    ///
    /// Never: one unit fits.
    fn one(r: u8) -> UnitColours {
        UnitColours::new(&[Rgb8::new(r, 2, 3)]).unwrap()
    }

    /// Checks that the newest frame wins, nothing queues, and a stop beats a waiting frame.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_newest_frame_wins_and_a_stop_beats_it() {
        let mailbox = Mailbox::default();
        mailbox.publish(one(1));
        mailbox.publish(one(2));
        assert_eq!(mailbox.take(), Take::Frame(one(2)));
        mailbox.publish(one(3));
        mailbox.stop();
        assert_eq!(mailbox.take(), Take::Stop);
        assert_eq!(mailbox.take(), Take::Stop);
    }

    /// Checks that a waiting thread wakes for a frame, that its end is seen in time, and that
    /// the first word on how it ended stands.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_waiting_thread_wakes_and_ends() {
        let mailbox = Arc::new(Mailbox::default());
        let held = Arc::clone(&mailbox);
        let thread = std::thread::spawn(move || {
            let taken = held.take();
            held.end(Ending::NotPutBack);
            taken
        });
        assert_eq!(mailbox.wait_end(Duration::from_millis(10)), None);
        mailbox.publish(one(9));
        assert_eq!(
            mailbox.wait_end(Duration::from_secs(5)),
            Some(Ending::NotPutBack)
        );
        mailbox.end(Ending::PutBack);
        assert_eq!(mailbox.wait_end(Duration::ZERO), Some(Ending::NotPutBack));
        assert!(mailbox.ended());
        assert_eq!(thread.join().unwrap(), Take::Frame(one(9)));
    }
}
