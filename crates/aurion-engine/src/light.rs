//! Colour arithmetic the effects share: mixing in linear light, brightness, the hue wheel and
//! the hash that seeds sparkles. All of it integer, so two machines agree to the bit.

use aurion_core::{Brightness, Rgb8};

use crate::{Turn, WHOLE};

/// Returns a channel in linear light, `0..=65025`.
///
/// Linear light is taken as the square of the encoded value: gamma 2.0, within a few percent
/// of the sRGB curve (exponent about 2.2) and exact to invert in integers.
fn linear(channel: u8) -> u32 {
    let value = u32::from(channel);
    value * value
}

/// Returns linear light `level` as an encoded channel, the square root rounded to nearest and
/// held at 255.
fn encoded(level: u32) -> u8 {
    let root = level.isqrt();
    let rounded = if level - root * root > root {
        root + 1
    } else {
        root
    };
    u8::try_from(rounded).unwrap_or(u8::MAX)
}

/// Returns `share` of the way from `from` to `to`, with `share` in `0..=WHOLE`, mixed in
/// linear light so a blend does not dip dark in the middle.
pub(crate) fn blend(from: Rgb8, to: Rgb8, share: u32) -> Rgb8 {
    let share = i64::from(share.min(WHOLE));
    let channel = |low: u8, high: u8| {
        let low = i64::from(linear(low));
        let high = i64::from(linear(high));
        let level = low + (high - low) * share / i64::from(WHOLE);
        encoded(u32::try_from(level).unwrap_or(0))
    };
    Rgb8::new(
        channel(from.r, to.r),
        channel(from.g, to.g),
        channel(from.b, to.b),
    )
}

/// Returns `share` of the way from `from` to `to`, mixed in linear light.
///
/// # Examples
///
/// ```
/// use aurion_core::Rgb8;
/// use aurion_engine::{Turn, mix};
///
/// assert_eq!(mix(Rgb8::BLACK, Rgb8::new(200, 100, 40), Turn(32_768)), Rgb8::new(141, 71, 28));
/// ```
#[must_use]
pub fn mix(from: Rgb8, to: Rgb8, share: Turn) -> Rgb8 {
    blend(from, to, u32::from(share.0))
}

/// Returns `colour` at `brightness`: each channel times the percentage, rounded down. Every
/// effect's colour passes through here and nowhere else.
#[must_use]
pub fn dim(colour: Rgb8, brightness: Brightness) -> Rgb8 {
    let percent = u32::from(brightness.percent());
    let channel = |value: u8| u8::try_from(u32::from(value) * percent / 100).unwrap_or(u8::MAX);
    Rgb8::new(channel(colour.r), channel(colour.g), channel(colour.b))
}

/// Returns the fully saturated colour `hue` of the way around the wheel, with `hue` in
/// `0..WHOLE`: red at 0, then yellow, green, cyan, blue and magenta at each sixth.
pub(crate) fn wheel(hue: u32) -> Rgb8 {
    let sixths = u64::from(hue % WHOLE) * 6;
    let within = (sixths % u64::from(WHOLE)) * 256 / u64::from(WHOLE);
    let rise = u8::try_from(within).unwrap_or(u8::MAX);
    let fall = u8::MAX - rise;
    match sixths / u64::from(WHOLE) {
        0 => Rgb8::new(255, rise, 0),
        1 => Rgb8::new(fall, 255, 0),
        2 => Rgb8::new(0, 255, rise),
        3 => Rgb8::new(0, fall, 255),
        4 => Rgb8::new(rise, 0, 255),
        _ => Rgb8::new(255, 0, fall),
    }
}

/// Returns the fully saturated colour `hue` of the way around the wheel: red at 0, then
/// yellow, green, cyan, blue and magenta at each sixth.
#[must_use]
pub fn hue(hue: Turn) -> Rgb8 {
    wheel(u32::from(hue.0))
}

/// The odd constant `SplitMix64` adds per step: 2^64 over the golden ratio (Steele, Lea and
/// Flood, "Fast splittable pseudorandom number generators", OOPSLA 2014).
const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;
/// `SplitMix64`'s first finaliser multiplier, from the same paper.
const MIX_1: u64 = 0xBF58_476D_1CE4_E5B9;
/// `SplitMix64`'s second finaliser multiplier, from the same paper.
const MIX_2: u64 = 0x94D0_49BB_1331_11EB;

/// Returns `value` scrambled by the `SplitMix64` finaliser: nearby inputs give unrelated
/// outputs, with no state, so a sparkle is a pure function of what it is seeded with.
pub(crate) const fn hash(value: u64) -> u64 {
    let mut z = value.wrapping_add(GOLDEN);
    z = (z ^ (z >> 30)).wrapping_mul(MIX_1);
    z = (z ^ (z >> 27)).wrapping_mul(MIX_2);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that mixing is in linear light: half way from black to a colour is brighter than
    /// half its values, the ends are exact, and channels stay apart.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn mixing_is_in_linear_light() {
        let colour = Rgb8::new(200, 100, 40);
        assert_eq!(
            blend(Rgb8::BLACK, colour, WHOLE / 2),
            Rgb8::new(141, 71, 28)
        );
        assert_eq!(blend(Rgb8::BLACK, colour, 0), Rgb8::BLACK);
        assert_eq!(blend(Rgb8::BLACK, colour, WHOLE), colour);
        assert_eq!(
            blend(Rgb8::new(255, 0, 0), Rgb8::new(0, 0, 255), WHOLE / 2),
            Rgb8::new(180, 0, 180)
        );
        assert_eq!(
            mix(Rgb8::new(10, 250, 30), Rgb8::new(250, 10, 30), Turn(0)),
            Rgb8::new(10, 250, 30)
        );
    }

    /// Checks that brightness scales each channel in order, rounding down.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn brightness_scales_each_channel() {
        let half = Brightness::new(50).unwrap();
        assert_eq!(dim(Rgb8::new(200, 101, 41), half), Rgb8::new(100, 50, 20));
        assert_eq!(
            dim(Rgb8::new(200, 101, 41), Brightness::FULL),
            Rgb8::new(200, 101, 41)
        );
        assert_eq!(
            dim(Rgb8::new(200, 101, 41), Brightness::new(0).unwrap()),
            Rgb8::BLACK
        );
    }

    /// Checks the wheel at red, a twelfth on (orange-yellow), green and magenta.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_wheel_runs_through_the_hues() {
        assert_eq!(wheel(0), Rgb8::new(255, 0, 0));
        assert_eq!(wheel(WHOLE / 12), Rgb8::new(255, 127, 0));
        assert_eq!(wheel(WHOLE / 3), Rgb8::new(0, 255, 0));
        assert_eq!(wheel(WHOLE * 5 / 6), Rgb8::new(255, 0, 255));
    }
}
