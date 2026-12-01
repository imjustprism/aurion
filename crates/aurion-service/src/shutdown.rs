//! Stopping the service: who asked, putting every device back within a bound, and the panic
//! hook that does the same when any thread panics.

use std::panic;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aurion_hal::pacing::Stopwatch;

use crate::fleet::Fleet;
use crate::mailbox::Ending;
use crate::{device, report};

/// How long a panic waits for every device to be put back before the process ends.
const PANIC_WAIT: Duration = Duration::from_secs(2);
/// How long a thread waiting for the stop sleeps before it looks again on its own.
const IDLE_WAKE: Duration = Duration::from_secs(60);

/// How far the stop has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Nobody asked yet.
    Running,
    /// Someone asked; devices are being put back.
    Asked,
    /// Every device is back, or given up on; the process may end.
    Done,
}

/// The stop of the whole service and the devices it puts back.
#[derive(Debug)]
pub(crate) struct Shutdown {
    /// How far the stop has come.
    phase: Mutex<Phase>,
    /// Rung when the phase moves.
    bell: Condvar,
    /// Every device thread, as started so far.
    fleet: Arc<Fleet>,
}

impl Shutdown {
    /// Returns a stop over the device threads of `fleet`.
    pub(crate) fn new(fleet: Arc<Fleet>) -> Self {
        Self {
            phase: Mutex::new(Phase::Running),
            bell: Condvar::new(),
            fleet,
        }
    }

    /// Returns the phase locked.
    fn phase(&self) -> MutexGuard<'_, Phase> {
        self.phase.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks the service to stop; asking again changes nothing.
    pub(crate) fn ask(&self) {
        let mut phase = self.phase();
        if *phase == Phase::Running {
            *phase = Phase::Asked;
        }
        self.bell.notify_all();
    }

    /// Waits until someone asks the service to stop.
    pub(crate) fn wait_asked(&self) {
        let mut phase = self.phase();
        while *phase == Phase::Running {
            phase = self
                .bell
                .wait_timeout(phase, IDLE_WAKE)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Returns whether someone asked the service to stop, for tests.
    #[cfg(test)]
    pub(crate) fn asked(&self) -> bool {
        *self.phase() != Phase::Running
    }

    /// Records that every device is back and the process may end.
    pub(crate) fn finish(&self) {
        *self.phase() = Phase::Done;
        self.bell.notify_all();
    }

    /// Waits up to `wait` for the stop to finish; returns whether it did.
    pub(crate) fn wait_done(&self, wait: Duration) -> bool {
        let phase = self.phase();
        let (phase, _) = self
            .bell
            .wait_timeout_while(phase, wait, |phase| *phase != Phase::Done)
            .unwrap_or_else(PoisonError::into_inner);
        *phase == Phase::Done
    }

    /// Tells every device thread to put its device back and end, then waits up to `wait` in
    /// all for them; returns how many devices were changed and not put back, or had not ended.
    pub(crate) fn stop_devices(&self, wait: Duration) -> usize {
        let mailboxes = self.fleet.mailboxes();
        for mailbox in &mailboxes {
            mailbox.stop();
        }
        let clock = Stopwatch::start();
        mailboxes
            .iter()
            .filter(
                |mailbox| match mailbox.wait_end(wait.saturating_sub(clock.elapsed())) {
                    Some(Ending::PutBack | Ending::Untouched) => false,
                    Some(Ending::NotPutBack) | None => true,
                },
            )
            .count()
    }
}

/// Installs a panic hook that puts every device back before the process ends.
///
/// After the usual message it puts this thread's device back if it has one, asks the service
/// to stop, and has every other device thread put its own back, waiting up to [`PANIC_WAIT`].
pub(crate) fn on_panic(shutdown: Arc<Shutdown>) {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        previous(info);
        device::restore_here();
        shutdown.ask();
        let left = shutdown.stop_devices(PANIC_WAIT);
        if left > 0 {
            report(&format!(
                "{left} devices were not put back before the panic ended the service"
            ));
        }
    }));
}
