//! The dither art the app shows: over the card while no device is connected, and at the top of
//! the settings window's About.
//!
//! Each picture is a bundled PNG of whole-pixel white dots on a transparent ground, decoded
//! once. The empty card's is laid out at half its size, so on a display at twice the scale
//! every dot is one device pixel; the About banner at its own size, cropped by its frame.

use std::sync::{Arc, LazyLock};

use gpui_kit::{Image, ImageFormat};

/// The empty card's picture: rings swept by a scan, [`EMPTY_SIZE`] px square.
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
        include_bytes!("../assets/art/ring-banner.png").to_vec(),
    ))
});

/// The empty card's picture's side, in pixels; it is shown at half that.
pub(crate) const EMPTY_SIZE: f32 = 480.;
/// The About banner's size, in pixels.
pub(crate) const ABOUT_SIZE: (f32, f32) = (960., 320.);

/// Returns the empty card's picture.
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

    /// Checks that the bundled pictures are the sizes the views lay them out by.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_pictures_are_the_sizes_laid_out() {
        let real = |(width, height): (u32, u32)| {
            let side = |value: u32| f32::from(u16::try_from(value).unwrap());
            (side(width), side(height))
        };
        assert_eq!(
            real(png_size(include_bytes!("../assets/art/empty-panel.png"))),
            (EMPTY_SIZE, EMPTY_SIZE)
        );
        assert_eq!(
            real(png_size(include_bytes!("../assets/art/ring-banner.png"))),
            ABOUT_SIZE
        );
    }
}
