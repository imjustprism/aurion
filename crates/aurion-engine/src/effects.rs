//! One small pure function per effect. Shares and phases are integers in `0..=WHOLE`, so a
//! render is the same on every machine.
//!
//! What only time decides (a phase, the colour every LED of a breath shares) is worked out
//! once per frame in [`Now::of`]; what the place decides, per LED, in [`Now::colour`].

use aurion_core::{Direction, EffectKind, EffectParams, Millis, Rgb8, RunAcross, Speed};

use crate::light::{blend, hash, wheel};
use crate::{Spot, WHOLE};

/// How long one breath takes at the middle speed, in milliseconds.
const BREATH_MS: u64 = 4000;
/// How long the rainbow takes to turn once at the middle speed, in milliseconds.
const RAINBOW_MS: u64 = 6000;
/// How long the wave band takes to travel its run once at the middle speed, in milliseconds.
const WAVE_MS: u64 = 2400;
/// How long the colour cycle takes to go round the wheel at the middle speed, in milliseconds.
const CYCLE_MS: u64 = 8000;
/// How long the comet takes to run its course once at the middle speed, in milliseconds.
const COMET_MS: u64 = 2000;
/// How long one sparkle lasts at the middle speed, in milliseconds.
const TWINKLE_MS: u64 = 1500;
/// How long the chase takes to step one block and gap at the middle speed, in milliseconds.
const CHASE_MS: u64 = 1600;
/// How long the aurora's first band takes to drift its run at the middle speed, in
/// milliseconds.
const AURORA_MS: u64 = 16_000;
/// How long the aurora's second band takes to drift back, in milliseconds; not a multiple of
/// the first, so the two rarely line up the same way.
const AURORA_BACK_MS: u64 = 23_000;
/// The dimmest a breath gets, a sixteenth of the colour's light, so the LEDs never quite go out.
const BREATH_FLOOR: u32 = WHOLE / 16;
/// The light outside the wave band, an eighth of the colour's.
const WAVE_FLOOR: u32 = WHOLE / 8;
/// The share of LEDs that sparkle at each density step, in percent.
const TWINKLE_PERCENT_PER_STEP: u64 = 4;

/// Returns `part * of / WHOLE`, for shares in `0..=WHOLE`.
fn scale(part: u32, of: u32) -> u32 {
    u32::try_from(u64::from(part) * u64::from(of) / u64::from(WHOLE)).unwrap_or(WHOLE)
}

/// Returns how far time `at` is through a cycle of `base_ms` at the middle speed, run at
/// `speed`, as a share in `0..WHOLE`.
///
/// All in `u64`: `(at * speed) mod cycle` is `((at mod cycle) * speed) mod cycle`, and every
/// product stays far below `u64::MAX`.
fn phase(at: Millis, speed: Speed, base_ms: u64) -> u32 {
    let cycle = base_ms
        .saturating_mul(u64::from(Speed::MIDDLE.get()))
        .max(1);
    let ticks = (at.0 % cycle).saturating_mul(u64::from(speed.get())) % cycle;
    u32::try_from(ticks.saturating_mul(u64::from(WHOLE)) / cycle).unwrap_or(0)
}

/// What every LED of one effect shares at one time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Now {
    /// Every LED shows this colour: solid, breathing and the colour cycle.
    Same(Rgb8),
    /// A gradient, which does not move.
    Gradient,
    /// A rainbow turned this far.
    Rainbow(u32),
    /// A wave whose band is this far along.
    Wave(u32),
    /// A comet whose head is this far along.
    Comet(u32),
    /// Twinkles at this many sparkle steps, in steps of 1/`WHOLE` of a sparkle.
    Twinkle(u128),
    /// A chase stepped this far.
    Chase(u32),
    /// An aurora's two bands drifted this far.
    Aurora(u32, u32),
}

impl Now {
    /// Returns what `effect` with `params` shares across its LEDs at time `at`.
    pub(crate) fn of(effect: EffectKind, params: &EffectParams, at: Millis) -> Self {
        let speed = params.speed;
        match effect {
            EffectKind::Solid => Self::Same(params.colour),
            EffectKind::Breathing => {
                Self::Same(breathing(params.colour, phase(at, speed, BREATH_MS)))
            }
            EffectKind::ColourCycle => Self::Same(wheel(phase(at, speed, CYCLE_MS))),
            EffectKind::Gradient => Self::Gradient,
            EffectKind::Rainbow => Self::Rainbow(phase(at, speed, RAINBOW_MS)),
            EffectKind::Wave => Self::Wave(phase(at, speed, WAVE_MS)),
            EffectKind::Comet => Self::Comet(phase(at, speed, COMET_MS)),
            EffectKind::Twinkle => Self::Twinkle(twinkle_ticks(at, speed)),
            EffectKind::Chase => Self::Chase(phase(at, speed, CHASE_MS)),
            EffectKind::Aurora => Self::Aurora(
                phase(at, speed, AURORA_MS),
                phase(at, speed, AURORA_BACK_MS),
            ),
        }
    }

    /// Returns the colour of the LED at `spot`, before brightness.
    pub(crate) fn colour(self, params: &EffectParams, spot: Spot) -> Rgb8 {
        match self {
            Self::Same(colour) => colour,
            Self::Gradient => gradient(params, spot),
            Self::Rainbow(phase) => rainbow(params, phase, spot),
            Self::Wave(phase) => wave(params, phase, spot),
            Self::Comet(head) => comet(params, head, spot),
            Self::Twinkle(ticks) => twinkle(params, ticks, spot),
            Self::Chase(phase) => chase(params, phase, spot),
            Self::Aurora(first, second) => aurora(params, (first, second), spot),
        }
    }
}

/// Returns a triangle over one cycle: 0 at the ends, `WHOLE` in the middle.
fn triangle(step: u32) -> u32 {
    let step = step % WHOLE;
    if step < WHOLE / 2 {
        step * 2
    } else {
        (WHOLE - step) * 2
    }
}

/// Returns the share `spot` sits along `direction`, from where it starts.
///
/// That is along the run forward or mirrored back, across the layout top to bottom or back,
/// or along a diagonal of the layout, the mean of the two. Along a device a direction is first
/// taken as [`Direction::along_device`] gives.
fn directed(spot: Spot, direction: Direction) -> u32 {
    let along = u32::from(spot.along.0);
    let across = u32::from(spot.across.0);
    let last = u32::from(u16::MAX);
    let direction = match spot.run {
        RunAcross::EachDevice => direction.along_device(),
        RunAcross::WholeLayout => direction,
    };
    match direction {
        Direction::Forward => along,
        Direction::Backward => u32::from(spot.mirror.0),
        Direction::Down => across,
        Direction::Up => last - across,
        Direction::DownRight => u32::midpoint(along, across),
        Direction::UpRight => u32::midpoint(along, last - across),
    }
}

/// Returns the size parameter as a share of the run: `step` twentieths, so 5 is a quarter.
fn twentieths(step: u8) -> u32 {
    u32::from(step) * WHOLE / 20
}

/// Breathing: `colour` rising and falling over [`BREATH_MS`], at `phase` of it, eased so it
/// lingers near dark.
fn breathing(colour: Rgb8, phase: u32) -> Rgb8 {
    let level = triangle(phase);
    let eased = scale(level, level);
    let share = BREATH_FLOOR + scale(eased, WHOLE - BREATH_FLOOR);
    blend(Rgb8::BLACK, colour, share)
}

/// Rainbow: the hues spread along the run, `size` fifths of the wheel end to end, turned
/// forward `phase` of a turn over [`RAINBOW_MS`].
fn rainbow(params: &EffectParams, phase: u32, spot: Spot) -> Rgb8 {
    let spread = u64::from(directed(spot, params.direction)) * u64::from(params.size.get()) / 5;
    let spread = u32::try_from(spread % u64::from(WHOLE)).unwrap_or(0);
    wheel((spread + WHOLE - phase) % WHOLE)
}

/// Wave: a bright band `size` twentieths wide, `phase` of the way along the run it travels
/// over [`WAVE_MS`], the rest at [`WAVE_FLOOR`].
fn wave(params: &EffectParams, phase: u32, spot: Spot) -> Rgb8 {
    let offset = (directed(spot, params.direction) + WHOLE - phase) % WHOLE;
    let distance = offset.min(WHOLE - offset);
    let half = twentieths(params.size.get()) / 2;
    let level = if distance < half {
        u32::try_from(u64::from(half - distance) * u64::from(WHOLE) / u64::from(half)).unwrap_or(0)
    } else {
        0
    };
    blend(
        Rgb8::BLACK,
        params.colour,
        WAVE_FLOOR + scale(level.min(WHOLE), WHOLE - WAVE_FLOOR),
    )
}

/// Gradient: the first colour at the start of the run blending to the second at its end.
fn gradient(params: &EffectParams, spot: Spot) -> Rgb8 {
    blend(
        params.colour,
        params.colour2,
        directed(spot, params.direction),
    )
}

/// Comet: a head `head` of the way along the run it runs over [`COMET_MS`], trailing a tail
/// `size` twentieths long whose light falls off with the square of the distance behind.
fn comet(params: &EffectParams, head: u32, spot: Spot) -> Rgb8 {
    let behind = (head + WHOLE - directed(spot, params.direction)) % WHOLE;
    let tail = twentieths(params.size.get()).max(1);
    let level = if behind < tail {
        u32::try_from(u64::from(tail - behind) * u64::from(WHOLE) / u64::from(tail)).unwrap_or(0)
    } else {
        0
    };
    blend(Rgb8::BLACK, params.colour, scale(level, level))
}

/// Returns how many sparkles of [`TWINKLE_MS`] have passed at time `at` at `speed`, in
/// steps of 1/`WHOLE` of a sparkle.
fn twinkle_ticks(at: Millis, speed: Speed) -> u128 {
    let cycle = (u128::from(TWINKLE_MS) * u128::from(Speed::MIDDLE.get())).max(1);
    u128::from(at.0) * u128::from(speed.get()) * u128::from(WHOLE) / cycle
}

/// Twinkle: sparkles of [`TWINKLE_MS`], lit by a hash of the LED's seed and the time, `ticks`
/// sparkle steps in.
///
/// Time is cut into sparkles offset per LED by its seed; in each, an LED lights when the hash
/// of its seed and the sparkle's number falls under the density, then fades with the square of
/// the time left.
fn twinkle(params: &EffectParams, ticks: u128, spot: Spot) -> Rgb8 {
    let ticks = ticks + u128::from(spot.seed & 0xFFFF);
    let sparkle = u64::try_from(ticks / u128::from(WHOLE)).unwrap_or(0);
    let left = WHOLE - u32::try_from(ticks % u128::from(WHOLE)).unwrap_or(0);
    let lit = hash((u64::from(spot.seed) << 32) ^ sparkle) % 100
        < u64::from(params.density.get()) * TWINKLE_PERCENT_PER_STEP;
    if lit {
        blend(Rgb8::BLACK, params.colour, scale(left, left))
    } else {
        Rgb8::BLACK
    }
}

/// Chase: blocks `size` fortieths long in the first colour, with gaps as long in the second,
/// stepped `phase` of one block and gap along, which takes [`CHASE_MS`].
fn chase(params: &EffectParams, phase: u32, spot: Spot) -> Rgb8 {
    let block = (u32::from(params.size.get()) * WHOLE / 40).max(1);
    let pattern = block * 2;
    let shift = scale(phase, pattern);
    let offset = (directed(spot, params.direction) % pattern + pattern - shift % pattern) % pattern;
    if offset < block {
        params.colour
    } else {
        params.colour2
    }
}

/// Aurora: two triangle bands of different lengths drifting opposite ways over [`AURORA_MS`]
/// and [`AURORA_BACK_MS`], drifted `phases` of each, averaged and eased, blending from the
/// second colour to the first.
fn aurora(params: &EffectParams, phases: (u32, u32), spot: Spot) -> Rgb8 {
    let along = u64::from(spot.along.0);
    let across = u32::from(spot.across.0) / 2;
    let bands = u64::from(params.size.get());
    let wrap = |value: u64| u32::try_from(value % u64::from(WHOLE)).unwrap_or(0);
    let first = triangle(wrap(along * bands / 4) + across + phases.0);
    let second = triangle(wrap(along * bands / 7) + WHOLE - phases.1);
    let level = u32::midpoint(first, second);
    let eased = scale(scale(level, level), 3 * WHOLE - 2 * level);
    blend(params.colour2, params.colour, eased)
}

#[cfg(test)]
mod tests {
    use aurion_core::{
        Brightness, Density, Direction, EffectKind, EffectParams, Lighting, Millis, Rgb8,
        RunAcross, Size, Speed,
    };

    use aurion_core::VariantArray as _;

    use crate::{Frame, Spot, Turn};

    /// Returns the colour `effect` with `params` gives the LED at `spot` at time `at`, at full
    /// brightness, as a frame of that lighting does.
    fn effect_colour(effect: EffectKind, params: &EffectParams, at: Millis, spot: Spot) -> Rgb8 {
        let lighting = Lighting {
            effect,
            params: *params,
            brightness: Brightness::FULL,
            run: spot.run,
        };
        Frame::new(&lighting, at).colour(spot)
    }

    /// The main colour of every test: its channels all differ, so a swap shows.
    const MAIN: Rgb8 = Rgb8::new(200, 100, 40);
    /// The second colour of every test, with channels in another order than [`MAIN`]'s.
    const SECOND: Rgb8 = Rgb8::new(30, 160, 90);
    /// LED 3 of a 12-LED ring: a quarter of the way along.
    const QUARTER: Turn = Turn(16_384);

    /// Returns the parameters of every test: the two colours, the middle steps, forward.
    fn params() -> EffectParams {
        EffectParams {
            colour: MAIN,
            colour2: SECOND,
            ..EffectParams::BASE
        }
    }

    /// Returns the parameters of every test running the other way.
    fn reversed() -> EffectParams {
        EffectParams {
            direction: Direction::Backward,
            ..params()
        }
    }

    /// Returns `effect` with `params` at time `ms` for the LED `along` its run.
    fn at(effect: EffectKind, params: &EffectParams, ms: u64, along: Turn) -> Rgb8 {
        let spot = Spot {
            along,
            across: Turn(0),
            mirror: Turn(u16::MAX - along.0),
            seed: 0,
            run: RunAcross::EachDevice,
        };
        effect_colour(effect, params, Millis(ms), spot)
    }

    /// Checks solid: the colour, whenever and wherever, and halved by half brightness.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn solid_holds_its_colour() {
        assert_eq!(at(EffectKind::Solid, &params(), 0, Turn(0)), MAIN);
        assert_eq!(at(EffectKind::Solid, &params(), 98_765, QUARTER), MAIN);
        let lighting = Lighting {
            effect: EffectKind::Solid,
            params: params(),
            brightness: Brightness::new(50).unwrap(),
            run: RunAcross::EachDevice,
        };
        let spot = Spot {
            along: QUARTER,
            across: Turn(0),
            mirror: Turn(u16::MAX - QUARTER.0),
            seed: 0,
            run: RunAcross::EachDevice,
        };
        assert_eq!(
            Frame::new(&lighting, Millis(0)).colour(spot),
            Rgb8::new(100, 50, 20)
        );
    }

    /// Checks breathing: a quarter of the colour at the start of a breath, full in the middle,
    /// between at a quarter, and twice as fast at speed 10.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn breathing_rises_and_falls() {
        let effect = EffectKind::Breathing;
        assert_eq!(at(effect, &params(), 0, QUARTER), Rgb8::new(50, 25, 10));
        assert_eq!(at(effect, &params(), 1000, QUARTER), Rgb8::new(109, 54, 22));
        assert_eq!(at(effect, &params(), 2000, QUARTER), MAIN);
        let fast = EffectParams {
            speed: Speed::new(10).unwrap(),
            ..params()
        };
        assert_eq!(at(effect, &fast, 1000, QUARTER), MAIN);
    }

    /// Checks the rainbow: green-yellow a quarter along at the start, turning towards red as
    /// time runs, the other way when reversed, and twice the spread at size 10.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn rainbow_spreads_and_turns() {
        let effect = EffectKind::Rainbow;
        assert_eq!(at(effect, &params(), 0, QUARTER), Rgb8::new(127, 255, 0));
        assert_eq!(at(effect, &params(), 1000, QUARTER), Rgb8::new(255, 128, 0));
        assert_eq!(
            at(effect, &reversed(), 1000, QUARTER),
            Rgb8::new(0, 128, 255)
        );
        let wide = EffectParams {
            size: Size::new(10).unwrap(),
            ..params()
        };
        assert_eq!(at(effect, &wide, 0, QUARTER), Rgb8::new(0, 255, 255));
    }

    /// Checks the wave: full at its band, an eighth of the light outside it, the band reaching
    /// a quarter of the way along after 600 ms, and not when reversed.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn wave_band_travels() {
        let effect = EffectKind::Wave;
        assert_eq!(at(effect, &params(), 0, Turn(0)), MAIN);
        assert_eq!(at(effect, &params(), 0, QUARTER), Rgb8::new(71, 35, 14));
        assert_eq!(at(effect, &params(), 600, QUARTER), MAIN);
        assert_eq!(at(effect, &reversed(), 600, QUARTER), Rgb8::new(71, 35, 14));
    }

    /// Checks the colour cycle: red at the start, then orange, then nearly back round through
    /// magenta, the same at every place.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn colour_cycle_turns_every_led_together() {
        let effect = EffectKind::ColourCycle;
        assert_eq!(at(effect, &params(), 0, QUARTER), Rgb8::new(255, 0, 0));
        assert_eq!(at(effect, &params(), 1000, Turn(0)), Rgb8::new(255, 192, 0));
        assert_eq!(at(effect, &params(), 1000, QUARTER), Rgb8::new(255, 192, 0));
        assert_eq!(at(effect, &params(), 7000, QUARTER), Rgb8::new(255, 0, 191));
    }

    /// Checks the gradient: the first colour at the start, the second at the end, a blend in
    /// linear light half way, and the ends swapped when reversed.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn gradient_blends_end_to_end() {
        let effect = EffectKind::Gradient;
        assert_eq!(at(effect, &params(), 0, Turn(0)), MAIN);
        assert_eq!(at(effect, &params(), 0, Turn(u16::MAX)), SECOND);
        assert_eq!(
            at(effect, &params(), 5000, Turn(32_768)),
            Rgb8::new(143, 133, 70)
        );
        assert_eq!(at(effect, &reversed(), 0, Turn(0)), SECOND);
    }

    /// Checks a gradient run backward along a 4-LED strip: the forward strip mirrored LED by
    /// LED, so its last LED takes the first colour exactly.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_reversed_gradient_mirrors_the_forward_one() {
        use aurion_core::{Along, LedCount, LedIndex, LedPos};
        let strip = |params: &EffectParams| -> Vec<Rgb8> {
            (0..4)
                .map(|index| {
                    let led = LedPos {
                        along: Along::new(LedIndex(index), LedCount::clamped(4)).unwrap(),
                        serial: aurion_core::DeviceSerial(index),
                        room: None,
                    };
                    let at = crate::spot(led, RunAcross::EachDevice, None);
                    effect_colour(EffectKind::Gradient, params, Millis(0), at)
                })
                .collect()
        };
        let forward = strip(&params());
        let backward = strip(&reversed());
        assert_eq!(forward[0], MAIN);
        assert_eq!(backward[3], MAIN);
        let mirrored: Vec<Rgb8> = forward.iter().rev().copied().collect();
        assert_eq!(backward, mirrored);
    }

    /// Checks the phase in `u64`, written out.
    ///
    /// 1000 ms at speed 5 through a 6 s cycle (30 000 ticks) is a sixth of a turn; the clock's
    /// last millisecond is 21 615 ticks into a cycle, times speed 7 is 151 305, 1 305 into
    /// one, which is 2 850 of 65 536; and two whole cycles at speed 10 are back at 0.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_phase_fits_in_u64() {
        let at = |ms: u64, step: u8| super::phase(Millis(ms), Speed::new(step).unwrap(), 6000);
        assert_eq!(at(1000, 5), 10_922);
        assert_eq!(at(u64::MAX, 7), 2850);
        assert_eq!(at(30_000, 10), 0);
    }

    /// Checks every direction across the layout, and the same spot along a device, where the
    /// ways across become forward or reverse.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn directions_run_across_the_layout_and_along_devices() {
        let spot = |run| Spot {
            along: Turn(16_384),
            across: Turn(49_152),
            mirror: Turn(49_151),
            seed: 0,
            run,
        };
        let each = |run| {
            Direction::VARIANTS
                .iter()
                .map(|direction| super::directed(spot(run), *direction))
                .collect::<Vec<u32>>()
        };
        assert_eq!(
            each(RunAcross::WholeLayout),
            [16_384, 49_151, 49_152, 16_383, 32_768, 16_383]
        );
        assert_eq!(
            each(RunAcross::EachDevice),
            [16_384, 49_151, 16_384, 49_151, 16_384, 16_384]
        );
        let down = EffectParams {
            direction: Direction::Down,
            ..params()
        };
        let top = Spot {
            along: Turn(u16::MAX),
            across: Turn(0),
            mirror: Turn(0),
            seed: 0,
            run: RunAcross::WholeLayout,
        };
        assert_eq!(
            effect_colour(EffectKind::Gradient, &down, Millis(0), top),
            MAIN
        );
    }

    /// Checks the comet: its head a quarter along at 500 ms, dimmer just behind it, faint far
    /// behind, and dark ahead of it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn comet_head_leads_a_fading_tail() {
        let effect = EffectKind::Comet;
        let comet = EffectParams {
            size: Size::new(3).unwrap(),
            ..params()
        };
        assert_eq!(at(effect, &comet, 500, QUARTER), MAIN);
        assert_eq!(at(effect, &comet, 550, QUARTER), Rgb8::new(167, 83, 33));
        assert_eq!(at(effect, &comet, 700, QUARTER), Rgb8::new(67, 33, 13));
        assert_eq!(at(effect, &comet, 400, QUARTER), Rgb8::BLACK);
    }

    /// Checks twinkle with written-out seeds: one LED lit at the start and fading by 700 ms,
    /// another dark at the start and lit at 700 ms, and none lit at density 1 where one was.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn twinkle_sparkles_from_seed_and_time() {
        let sparkle = |seed: u32, ms: u64, params: &EffectParams| {
            let spot = Spot {
                along: Turn(0),
                across: Turn(0),
                mirror: Turn(u16::MAX),
                seed,
                run: RunAcross::EachDevice,
            };
            effect_colour(EffectKind::Twinkle, params, Millis(ms), spot)
        };
        assert_eq!(sparkle(487_265_508, 0, &params()), Rgb8::new(184, 92, 37));
        assert_eq!(sparkle(487_265_508, 700, &params()), Rgb8::new(90, 45, 18));
        assert_eq!(sparkle(3_177_489_881, 0, &params()), Rgb8::BLACK);
        assert_eq!(
            sparkle(3_177_489_881, 700, &params()),
            Rgb8::new(177, 89, 35)
        );
        let sparse = EffectParams {
            density: Density::new(1).unwrap(),
            ..params()
        };
        assert_eq!(sparkle(487_265_508, 0, &sparse), Rgb8::BLACK);
    }

    /// Checks the chase: a block of the first colour at the start, the gap's colour after it,
    /// and the two swapped a quarter step later.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn chase_steps_blocks_along() {
        let effect = EffectKind::Chase;
        assert_eq!(at(effect, &params(), 0, Turn(0)), MAIN);
        assert_eq!(at(effect, &params(), 0, Turn(9000)), SECOND);
        assert_eq!(at(effect, &params(), 400, Turn(0)), SECOND);
        assert_eq!(at(effect, &params(), 400, Turn(9000)), MAIN);
    }

    /// Checks the aurora: the second colour at the start of the run, blends of the two along
    /// it and as time drifts, and another blend further across the layout.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn aurora_drifts_between_its_colours() {
        let effect = EffectKind::Aurora;
        assert_eq!(at(effect, &params(), 0, Turn(0)), SECOND);
        assert_eq!(at(effect, &params(), 0, QUARTER), Rgb8::new(141, 134, 70));
        assert_eq!(
            at(effect, &params(), 4000, QUARTER),
            Rgb8::new(131, 138, 74)
        );
        let across = Spot {
            along: QUARTER,
            across: Turn(u16::MAX),
            mirror: Turn(u16::MAX - QUARTER.0),
            seed: 0,
            run: RunAcross::WholeLayout,
        };
        assert_eq!(
            effect_colour(effect, &params(), Millis(0), across),
            Rgb8::new(113, 144, 78)
        );
    }

    /// Checks that what each effect says of itself is what its function does.
    ///
    /// It animates exactly when some LED changes over time, and it is spatial exactly when
    /// LEDs at different places but with one seed, so sparkles do not count, differ at one
    /// time.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn effects_say_what_their_functions_do() {
        let spots: Vec<Spot> = (0..12_u16)
            .map(|index| Spot {
                along: Turn(index * 5461),
                across: Turn(index * 3000),
                mirror: Turn(u16::MAX - index * 5461),
                seed: 7,
                run: RunAcross::WholeLayout,
            })
            .collect();
        let seeded: Vec<Spot> = (0..40_u32)
            .map(|seed| Spot {
                seed: seed.wrapping_mul(2_654_435_761),
                ..spots[3]
            })
            .collect();
        let times = [0, 130, 250, 500, 1000, 2700, 5000];
        for effect in EffectKind::VARIANTS.iter().copied() {
            let at = |ms: u64, spot: Spot| effect_colour(effect, &params(), Millis(ms), spot);
            let moves = spots
                .iter()
                .chain(&seeded)
                .any(|spot| times.iter().any(|ms| at(*ms, *spot) != at(0, *spot)));
            assert_eq!(moves, effect.animates(), "{effect:?} animates");
            let varies = times
                .iter()
                .any(|ms| spots.iter().any(|spot| at(*ms, *spot) != at(*ms, spots[0])));
            assert_eq!(varies, effect.spatial(), "{effect:?} spatial");
        }
    }

    /// Checks that every effect takes any place and any time up to the clock's last
    /// millisecond without panicking, and that at brightness 0 every one is black there.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_effect_takes_any_time_and_place() {
        for effect in EffectKind::VARIANTS.iter().copied() {
            let dark = Lighting {
                effect,
                params: params(),
                brightness: Brightness::new(0).unwrap(),
                run: RunAcross::WholeLayout,
            };
            for step in 0..1000_u16 {
                let spot = Spot {
                    along: Turn(step.wrapping_mul(65)),
                    across: Turn(step.wrapping_mul(31)),
                    mirror: Turn(step.wrapping_mul(17)),
                    seed: u32::from(step).wrapping_mul(2_654_435_761),
                    run: RunAcross::WholeLayout,
                };
                for ms in [0, 17, 123_456, u64::MAX] {
                    let frame = Frame::new(&dark, Millis(ms));
                    assert_eq!(frame.colour(spot), Rgb8::BLACK, "{effect:?}");
                }
            }
        }
    }
}
