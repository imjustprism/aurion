//! Times the stage's fan rings for one frame of the sample hub: the primitives the live layer
//! hands the window, and the nanoseconds it takes to work them out.
//!
//! Run with `cargo bench -p aurion-ui --bench rings`. The hub's twelve fans, each of eight hub
//! LEDs and twelve outer ones, are placed at [`FAN`] px for [`FRAMES`] frames, the drawings
//! built once as the layout builds them, and each LED's colour converted as the layer does.
//! The window's own work per primitive (the atlas lookup, the scene) is not timed. The best of
//! [`ROUNDS`] rounds is printed, so a busy machine reads high rather than low.

#[path = "../src/rings.rs"]
#[cfg_attr(
    test,
    expect(
        unused_imports,
        clippy::missing_docs_in_private_items,
        reason = "the module's tests run with the app's, not in the bench"
    )
)]
mod rings;

use std::hint::black_box;

use aurion_core::Rgb8;
use aurion_hal::pacing::Stopwatch;
use gpui_kit::{Hsla, point, px, rgb};
use rings::{Ring, RingArt};

/// The fans on the sample hub: four ports of three.
const FANS: u16 = 12;
/// A fan's size on the hub page at 1264 by 792, in pixels.
const FAN: f32 = 150.;
/// The LEDs on a fan's hub ring and outer ring.
const LEDS: (usize, usize) = (8, 12);
/// The frames timed in each round.
const FRAMES: u32 = 200;
/// The rounds; the fastest is kept.
const ROUNDS: usize = 5;

/// Returns the frame's primitives after placing every fan's rings once, each LED's colour
/// converted as the layer converts it.
fn frame(rings: &[RingArt; 2], leds: &[Rgb8]) -> usize {
    let mut primitives = 0;
    for fan in 0..FANS {
        let centre = point(px(f32::from(fan) * (FAN + 2.)), px(FAN / 2.));
        for ring in rings {
            ring.place((centre, FAN), 1., |k, bounds, turn| {
                let led = leds.get(k).copied().unwrap_or(Rgb8::BLACK);
                let colour = Hsla::from(rgb(u32::from_be_bytes([0, led.r, led.g, led.b])));
                black_box((bounds, turn, colour, &ring.key, ring.svg.len()));
                primitives += 1;
            });
        }
    }
    primitives
}

/// Prints the primitives a frame of the hub's rings takes and the nanoseconds to work them out.
#[expect(clippy::print_stdout, reason = "a bench prints its results")]
fn main() {
    let (Some(hub), Some(outer)) = (
        RingArt::new(Ring::Hub, LEDS.0),
        RingArt::new(Ring::Outer, LEDS.1),
    ) else {
        return;
    };
    let rings = [hub, outer];
    let leds: Vec<Rgb8> = (0..=u8::MAX)
        .map(|level| Rgb8::new(level, 128, 255 - level))
        .collect();
    let mut primitives = 0;
    let mut best = u128::MAX;
    for _ in 0..ROUNDS {
        let watch = Stopwatch::start();
        for _ in 0..FRAMES {
            primitives = frame(&rings, &leds);
        }
        best = best.min(watch.elapsed().as_nanos() / u128::from(FRAMES));
    }
    let leds_a_fan: usize = rings.iter().map(RingArt::leds).sum();
    println!(
        "rings: {primitives} primitives a frame for {FANS} fans of {leds_a_fan} LEDs at {FAN} px, \
         {best} ns a frame"
    );
}
