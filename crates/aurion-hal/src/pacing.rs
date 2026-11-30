//! Device pacing: the one place Aurion reads the clock and sleeps.

use std::time::{Duration, Instant};

/// Holds writes to one device at least a minimum gap apart.
#[derive(Debug)]
pub struct Pacer {
    /// The shortest time between two writes.
    gap: Duration,
    /// When the last write was let through, if any.
    last: Option<Instant>,
}

impl Pacer {
    /// Returns a pacer that keeps writes at least `gap` apart.
    #[must_use]
    pub const fn new(gap: Duration) -> Self {
        Self { gap, last: None }
    }

    /// Blocks until `gap` has passed since the last call, then records this one.
    #[expect(
        clippy::disallowed_methods,
        reason = "pacing is the one module that reads the clock and sleeps"
    )]
    pub fn wait(&mut self) {
        if let Some(last) = self.last {
            let since = last.elapsed();
            if since < self.gap {
                std::thread::sleep(self.gap.saturating_sub(since));
            }
        }
        self.last = Some(Instant::now());
    }
}

/// Measures how long something takes, for benches; reads the clock here so nothing else does.
#[derive(Clone, Copy, Debug)]
pub struct Stopwatch(Instant);

impl Stopwatch {
    /// Returns a stopwatch started now.
    #[must_use]
    #[expect(
        clippy::disallowed_methods,
        reason = "pacing is the one module that reads the clock and sleeps"
    )]
    pub fn start() -> Self {
        Self(Instant::now())
    }

    /// Returns the time since the stopwatch started.
    #[must_use]
    pub fn elapsed(self) -> Duration {
        self.0.elapsed()
    }
}

/// Blocks for `time`, for a device that needs a pause after a command before the next one.
#[expect(
    clippy::disallowed_methods,
    reason = "pacing is the one module that reads the clock and sleeps"
)]
pub fn settle(time: Duration) {
    std::thread::sleep(time);
}
