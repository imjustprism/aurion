//! Times a frame of every effect over a long strip: the nanoseconds the engine takes per LED.
//!
//! Run with `cargo bench -p aurion-engine`. Each effect renders [`LEDS`] LEDs along one strip
//! for [`FRAMES`] frames 16 ms apart, the way the app renders a frame; the best of [`ROUNDS`]
//! rounds is printed, so a busy machine reads high rather than low.

use std::hint::black_box;
use std::time::Duration;

use aurion_core::{
    Along, DeviceSerial, EffectKind, LedCount, LedIndex, LedPos, Lighting, Millis, Rgb8, RunAcross,
    VariantArray as _,
};
use aurion_engine::{colour, spot};
use aurion_hal::pacing::Stopwatch;

/// The LEDs on the strip: one full IT5711 header.
const LEDS: u16 = 1024;
/// The frames timed in each round.
const FRAMES: u64 = 200;
/// The rounds; the fastest is kept.
const ROUNDS: usize = 5;
/// The time between two frames, in milliseconds.
const FRAME_MS: u64 = 16;

/// Returns the time [`FRAMES`] frames of `lighting` over `leds` take; each frame's colours are
/// passed through [`black_box`] so the work cannot be skipped.
fn time(lighting: &Lighting, leds: &mut [Rgb8]) -> Duration {
    let count = LedCount::clamped(LEDS);
    let watch = Stopwatch::start();
    for frame in 0..FRAMES {
        let at = Millis(frame * FRAME_MS);
        for (led, index) in leds.iter_mut().zip(0_u16..) {
            let Some(along) = Along::new(LedIndex(index), count) else {
                continue;
            };
            let pos = LedPos {
                along,
                serial: DeviceSerial(index),
                room: None,
            };
            *led = colour(lighting, at, spot(pos, lighting.run, None));
        }
        black_box(&mut *leds);
    }
    watch.elapsed()
}

/// Prints the nanoseconds per LED of each effect, and of all of them together.
#[expect(clippy::print_stdout, reason = "a bench prints its results")]
fn main() {
    let mut leds = vec![Rgb8::BLACK; usize::from(LEDS)];
    let per_led = |taken: Duration| {
        let rendered = u128::from(LEDS) * u128::from(FRAMES);
        taken.as_nanos() * 1000 / rendered.max(1)
    };
    let mut total = 0;
    for effect in EffectKind::VARIANTS.iter().copied() {
        let lighting = Lighting {
            run: RunAcross::EachDevice,
            ..Lighting::of(effect)
        };
        let best = (0..ROUNDS)
            .map(|_| time(&lighting, &mut leds))
            .min()
            .unwrap_or_default();
        let thousandths = per_led(best);
        total += thousandths;
        println!(
            "{:<13} {:>4}.{:03} ns per LED",
            effect.name(),
            thousandths / 1000,
            thousandths % 1000
        );
    }
    let mean = total / u128::try_from(EffectKind::VARIANTS.len()).unwrap_or(1);
    println!(
        "{:<13} {:>4}.{:03} ns per LED",
        "mean",
        mean / 1000,
        mean % 1000
    );
}
