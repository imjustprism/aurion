//! The app window's frame as the system draws it: its rounded corners and its edge's colour.
//!
//! On Windows the desktop window manager draws both; this asks it for round corners and an
//! edge in the app's own tone. Elsewhere it does nothing, the system's frame staying as it is.

use std::num::NonZeroIsize;

use thiserror::Error;

/// A window's system handle, as the windowing library gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowHandle(pub NonZeroIsize);

/// The colour of the window's 1 px edge, 8 bits a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeColour {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl EdgeColour {
    /// Returns the colour as Windows writes one, `0x00BBGGRR`.
    #[must_use]
    pub const fn colorref(self) -> u32 {
        u32::from_le_bytes([self.r, self.g, self.b, 0])
    }
}

/// Why the frame was not set.
#[derive(Debug, Error)]
pub enum FrameError {
    /// The window manager refused one attribute, named here.
    #[error("the window manager refused the window's {what}: {source}")]
    Refused {
        /// The attribute: `corners` or `edge colour`.
        what: &'static str,
        /// The system's error.
        source: std::io::Error,
    },
}

/// Asks the system to draw `window` with round corners and a 1 px edge in `edge`.
///
/// # Errors
///
/// [`FrameError::Refused`] when the window manager refuses an attribute, as Windows before 11
/// does; the window keeps the system's frame.
pub fn set_frame(window: WindowHandle, edge: EdgeColour) -> Result<(), FrameError> {
    #[cfg(windows)]
    {
        crate::frame_win::set_frame(window, edge)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, edge);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks an edge colour as Windows writes it: red in the low byte, blue in the third.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn edge_colours_are_written_blue_green_red() {
        let edge = EdgeColour {
            r: 0x1E,
            g: 0x2D,
            b: 0x3C,
        };
        assert_eq!(edge.colorref(), 0x003C_2D1E);
    }
}
