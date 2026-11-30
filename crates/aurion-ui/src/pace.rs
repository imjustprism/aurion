//! The frame cap and the frame rate: when an animation frame is due, and how many a second
//! were drawn.
//!
//! GPUI offers a frame at every display tick and has no cap for a window in use, so a 240 Hz
//! panel would draw 240 frames a second. A view that animates asks the live layer for a frame
//! ([`crate::live::ask_frame`]); at each tick the layer asks [`Pacer::due`] whether one is
//! due, and draws only then. Pure: times in, answers out.

use std::time::Duration;

/// The gap between frames at full LED animation: 60 frames a second.
pub(crate) const FULL: Duration = Duration::from_nanos(16_666_667);
/// The gap between frames while LED animation is reduced: 30 frames a second.
pub(crate) const REDUCED: Duration = Duration::from_nanos(33_333_333);

/// Decides at each display tick whether a frame is due, keeping frames a set gap apart on
/// average whatever the display's rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pacer {
    /// When the next frame is due, on a schedule one gap apart; `None` before the first.
    next: Option<Duration>,
    /// When the last tick came.
    last_tick: Option<Duration>,
    /// The gap between the last two ticks: the display's frame time.
    tick: Duration,
}

impl Pacer {
    /// Returns whether a frame is due at the tick `now`, for frames `gap` apart, and counts
    /// the tick.
    ///
    /// A frame is due once `now` is within half a tick of the schedule, so a display as fast
    /// as the cap draws every tick and a faster one the tick nearest each frame. A frame that
    /// came more than a gap late starts the schedule again from now, never drawing several
    /// to catch up.
    pub(crate) fn due(&mut self, now: Duration, gap: Duration) -> bool {
        if let Some(last) = self.last_tick {
            self.tick = now.saturating_sub(last);
        }
        self.last_tick = Some(now);
        let slack = self.tick.min(gap) / 2;
        let due = self
            .next
            .is_none_or(|next| now.saturating_add(slack) >= next);
        if due {
            let planned = self.next.unwrap_or(now).saturating_add(gap);
            self.next = Some(if planned <= now {
                now.saturating_add(gap)
            } else {
                planned
            });
        }
        due
    }
}

/// How much one new gap moves the averaged gap: a tenth.
const WEIGHT: u128 = 10;

/// Whether a frame follows the one before in a run of animation frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Run {
    /// The frame before asked for this one.
    Continues,
    /// The frame before did not ask for this one, so the gap since it says nothing.
    Starts,
}

/// The frame rate while frames are drawn one after another: the gap between them averaged
/// over recent frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rate {
    /// When the last frame was drawn.
    last: Option<Duration>,
    /// The gap between frames, averaged; `None` until two frames in a row are known.
    gap: Option<Duration>,
}

impl Rate {
    /// Returns the rate after a frame drawn at `now`; it starts over when `run` starts.
    #[must_use]
    pub(crate) fn next(self, now: Duration, run: Run) -> Self {
        let gap = match (run, self.last) {
            (Run::Continues, Some(last)) => {
                let new = now.saturating_sub(last).as_nanos();
                let averaged = self.gap.map_or(new, |old| {
                    let old = old.as_nanos();
                    if new >= old {
                        old + (new - old) / WEIGHT
                    } else {
                        old - (old - new) / WEIGHT
                    }
                });
                Some(Duration::from_nanos(
                    u64::try_from(averaged).unwrap_or(u64::MAX),
                ))
            }
            (Run::Continues | Run::Starts, _) => None,
        };
        Self {
            last: Some(now),
            gap,
        }
    }

    /// Returns the frames a second, rounded to the nearest whole frame; `None` until known.
    pub(crate) fn per_second(self) -> Option<u32> {
        let gap = self.gap?.as_nanos();
        let second = Duration::from_secs(1).as_nanos();
        (gap > 0).then(|| u32::try_from((second + gap / 2) / gap).unwrap_or(u32::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns which of `ticks` ticks of a display at `hz` draw a frame `gap` apart, as tick
    /// numbers.
    fn drawn(hz: u64, ticks: u64, gap: Duration) -> Vec<u64> {
        let mut pacer = Pacer::default();
        (0..ticks)
            .filter(|tick| pacer.due(Duration::from_nanos(tick * 1_000_000_000 / hz), gap))
            .collect()
    }

    /// Checks a 60 Hz display at the full cap: every tick draws.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_60_hz_display_never_skips() {
        assert_eq!(drawn(60, 120, FULL), (0..120).collect::<Vec<u64>>());
    }

    /// Checks a 240 Hz display: every fourth tick draws, 60 in a second.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_240_hz_display_draws_every_fourth_tick() {
        let frames = drawn(240, 240, FULL);
        assert_eq!(frames.len(), 60);
        assert_eq!(&frames[..4], &[0, 4, 8, 12]);
        assert!(frames.windows(2).all(|pair| pair[1] - pair[0] == 4));
    }

    /// Checks a 144 Hz display: frames two and three ticks apart, 60 in a second.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_144_hz_display_averages_60() {
        let frames = drawn(144, 144, FULL);
        assert_eq!(frames.len(), 60);
        assert_eq!(&frames[..6], &[0, 2, 5, 7, 10, 12]);
        assert!(
            frames
                .windows(2)
                .all(|pair| matches!(pair[1] - pair[0], 2 | 3))
        );
    }

    /// Checks reduced animation on a 60 Hz display: every other tick, 30 in a second.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reduced_animation_draws_30() {
        let frames = drawn(60, 60, REDUCED);
        assert_eq!(frames.len(), 30);
        assert_eq!(&frames[..3], &[0, 2, 4]);
    }

    /// Checks a stall: a tick a quarter second late draws once, then the schedule starts
    /// from it instead of drawing every tick to catch up.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_stall_does_not_catch_up() {
        let ms = Duration::from_millis;
        let mut pacer = Pacer::default();
        assert!(pacer.due(ms(0), FULL));
        assert!(pacer.due(ms(250), FULL));
        assert!(!pacer.due(ms(254), FULL));
        assert!(!pacer.due(ms(258), FULL));
        assert!(pacer.due(ms(266), FULL));
    }

    /// Checks the frame rate: none from one frame, the gap averaged (a 50 Hz run, then one
    /// 10 ms gap moves it a tenth of the way), and none after a frame outside the run.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_rate_averages_the_gap() {
        let ms = Duration::from_millis;
        let first = Rate::default().next(ms(1000), Run::Continues);
        assert_eq!(first.per_second(), None);
        let second = first.next(ms(1020), Run::Continues);
        assert_eq!(second.per_second(), Some(50));
        let third = second.next(ms(1030), Run::Continues);
        assert_eq!(third.gap, Some(ms(19)));
        assert_eq!(third.per_second(), Some(53));
        assert_eq!(third.next(ms(1050), Run::Starts).per_second(), None);
    }
}
