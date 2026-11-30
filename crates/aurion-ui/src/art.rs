//! The dither art the app shows: on the stage while no device is connected, and at the top of
//! the settings window's About.
//!
//! Each picture is a bundled PNG of whole-pixel dots, decoded once and laid out at its own size
//! in logical pixels, so at 100% display scale every dot is one device pixel; on a display
//! scaled past that, the window scales the picture with everything else and its dots soften.

use std::sync::{Arc, LazyLock};

use gpui_kit::{Image, ImageFormat};

/// The empty stage's picture: rings swept by a scan, [`EMPTY_SIDE`] px square.
static EMPTY: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../assets/art/empty-panel.png").to_vec(),
    ))
});

/// The About banner: a ring of light, [`ABOUT_SIZE`] px.
static ABOUT: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../assets/art/hero-banner.png").to_vec(),
    ))
});

/// The empty stage picture's side, in pixels: small enough that it and the stage's padding fit
/// the stage at the minimum window with both panels open.
pub(crate) const EMPTY_SIDE: f32 = 428.;
/// The About banner's size, in pixels.
pub(crate) const ABOUT_SIZE: (f32, f32) = (960., 320.);

/// Returns the empty stage's picture.
pub(crate) fn empty() -> Arc<Image> {
    Arc::clone(&EMPTY)
}

/// Returns the About banner.
pub(crate) fn about() -> Arc<Image> {
    Arc::clone(&ABOUT)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the width and height a PNG's header gives.
    fn png_size(bytes: &[u8]) -> (u32, u32) {
        let word = |at: usize| {
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        (word(16), word(20))
    }

    /// Checks that the bundled pictures are the sizes the views lay them out at, so none is
    /// scaled at 100% display scale.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_pictures_are_shown_at_their_own_size() {
        let real = |(width, height): (u32, u32)| {
            let side = |value: u32| f32::from(u16::try_from(value).unwrap());
            (side(width), side(height))
        };
        assert_eq!(
            real(png_size(include_bytes!("../assets/art/empty-panel.png"))),
            (EMPTY_SIDE, EMPTY_SIDE)
        );
        assert_eq!(
            real(png_size(include_bytes!("../assets/art/hero-banner.png"))),
            ABOUT_SIZE
        );
    }
}
