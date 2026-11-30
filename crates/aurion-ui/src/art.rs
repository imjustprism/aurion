//! The dither art the app shows: on the stage while no device is connected, and at the top of
//! the settings window's About.
//!
//! Each picture is a bundled PNG of whole-pixel dots, decoded once and shown at its own size,
//! never scaled, so its dots stay whole. They are made by `target/dither-art/make.py`.

use std::sync::{Arc, LazyLock};

use gpui_kit::{Image, ImageFormat};

/// The empty stage's picture: rings swept by a scan, 480 px square.
static EMPTY: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../assets/art/empty-panel.png").to_vec(),
    ))
});

/// The About banner: a ring of light, 960 by 320 px.
static ABOUT: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../assets/art/hero-banner.png").to_vec(),
    ))
});

/// The empty stage picture's side, in pixels.
pub(crate) const EMPTY_SIDE: f32 = 480.;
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
    /// Returns the width and height a PNG's header gives.
    fn png_size(bytes: &[u8]) -> (u32, u32) {
        let word = |at: usize| {
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        (word(16), word(20))
    }

    /// Checks that the bundled pictures are the sizes the views show them at, so none is
    /// scaled.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_pictures_are_shown_at_their_own_size() {
        assert_eq!(
            png_size(include_bytes!("../assets/art/empty-panel.png")),
            (480, 480)
        );
        assert_eq!(
            png_size(include_bytes!("../assets/art/hero-banner.png")),
            (960, 320)
        );
    }
}
