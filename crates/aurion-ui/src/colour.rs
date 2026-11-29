//! Conversions between the model's 8-bit colours, GPUI's colours and the `#RRGGBB` text the
//! hex input shows.

use aurion_core::Rgb8;
use gpui_kit::{Hsla, Rgba, rgb};

/// Returns `colour` as a GPUI colour.
pub(crate) fn to_hsla(colour: Rgb8) -> Hsla {
    Hsla::from(rgb(u32::from_be_bytes([0, colour.r, colour.g, colour.b])))
}

/// Returns `share` of full intensity, 0 to 1, as a channel, rounded to the nearest step.
fn channel(share: f32) -> u8 {
    let target = share.clamp(0., 1.) * 255.;
    (0..=u8::MAX)
        .rev()
        .find(|step| f32::from(*step) <= target + 0.5)
        .unwrap_or(0)
}

/// Returns the fully saturated, full-intensity colour `hue` turns around the colour wheel:
/// red at 0, yellow at a sixth, and so on, wrapping outside `0..1`.
pub(crate) fn from_hue(hue: f32) -> Rgb8 {
    let sixths = hue.rem_euclid(1.) * 6.;
    let rise = sixths.fract();
    let fall = 1. - rise;
    let (r, g, b) = match (0..6_u8).find(|sector| f32::from(*sector + 1) > sixths) {
        Some(0) => (1., rise, 0.),
        Some(1) => (fall, 1., 0.),
        Some(2) => (0., 1., rise),
        Some(3) => (0., fall, 1.),
        Some(4) => (rise, 0., 1.),
        Some(_) | None => (1., 0., fall),
    };
    Rgb8::new(channel(r), channel(g), channel(b))
}

/// Returns `colour` as GPUI's red, green, blue and alpha.
pub(crate) fn to_rgba(colour: Rgb8) -> Rgba {
    rgb(u32::from_be_bytes([0, colour.r, colour.g, colour.b]))
}

/// Returns `colour` as 8-bit red, green and blue, dropping alpha.
pub(crate) fn from_rgba(colour: Rgba) -> Rgb8 {
    let [r, g, b, _] = u32::from(colour).to_be_bytes();
    Rgb8::new(r, g, b)
}

/// Returns `colour` as `#RRGGBB` in capitals, such as `#FF7A00`.
pub(crate) fn to_hex(colour: Rgb8) -> String {
    format!("#{:02X}{:02X}{:02X}", colour.r, colour.g, colour.b)
}

/// Returns the colour `text` names as six hex digits, with or without a leading `#` and
/// surrounding spaces, or `None` when it is not one.
pub(crate) fn from_hex(text: &str) -> Option<Rgb8> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some(Rgb8::new(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Rgba;

    /// Checks that red, green and blue keep their places on the way to GPUI.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn channels_keep_their_order() {
        let packed = u32::from(Rgba::from(to_hsla(Rgb8::new(250, 20, 130))));
        assert_eq!(packed.to_be_bytes(), [250, 20, 130, 255]);
    }

    /// Checks that hex text round-trips and keeps channels apart.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn hex_text_names_the_colour() {
        assert_eq!(to_hex(Rgb8::new(255, 122, 0)), "#FF7A00");
        assert_eq!(from_hex("#FF7A00"), Some(Rgb8::new(255, 122, 0)));
        assert_eq!(from_hex(" 0a10ff "), Some(Rgb8::new(10, 16, 255)));
    }

    /// Checks that text that is not six hex digits is refused: too short, too long, a sign,
    /// a non-hex letter, a doubled hash.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn hex_text_refuses_anything_else() {
        assert_eq!(from_hex("#FFF"), None);
        assert_eq!(from_hex("#FF7A001"), None);
        assert_eq!(from_hex("+F7A00"), None);
        assert_eq!(from_hex("#GG7A00"), None);
        assert_eq!(from_hex("##FF7A00"), None);
        assert_eq!(from_hex(""), None);
    }

    /// Checks the hue wheel: red at 0 and 1, yellow at a sixth, cyan at a half, blue at two
    /// thirds, and a point between red and yellow.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn hues_go_round_the_wheel() {
        assert_eq!(from_hue(0.), Rgb8::new(255, 0, 0));
        assert_eq!(from_hue(1.), Rgb8::new(255, 0, 0));
        assert_eq!(from_hue(1. / 6.), Rgb8::new(255, 255, 0));
        assert_eq!(from_hue(0.5), Rgb8::new(0, 255, 255));
        assert_eq!(from_hue(2. / 3.), Rgb8::new(0, 0, 255));
        assert_eq!(from_hue(1. / 12.), Rgb8::new(255, 128, 0));
    }
}
