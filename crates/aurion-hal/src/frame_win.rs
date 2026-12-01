//! The Windows half of [`crate::frame`]: two desktop window manager attributes.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to the desktop window manager's window attributes"
)]

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWMWINDOWATTRIBUTE,
    DwmSetWindowAttribute,
};

use crate::frame::{EdgeColour, FrameError, WindowHandle};

/// Sets attribute `which` of `hwnd` to the four bytes `value`, naming it `what` in a refusal.
///
/// # Errors
///
/// [`FrameError::Refused`] when the window manager refuses it.
fn set(
    hwnd: HWND,
    (which, what): (DWMWINDOWATTRIBUTE, &'static str),
    value: u32,
) -> Result<(), FrameError> {
    let size = u32::try_from(size_of::<u32>()).unwrap_or(4);
    // SAFETY: `value` is a live u32 for the length of the call and `size` is its size, which is
    // what both attributes take; a stale handle makes the call fail, not misbehave.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            which,
            std::ptr::from_ref(&value).cast::<c_void>(),
            size,
        )
    }
    .map_err(|error| FrameError::Refused {
        what,
        source: std::io::Error::from(error),
    })
}

/// Asks the window manager to round `window`'s corners and draw its edge in `edge`.
///
/// # Errors
///
/// [`FrameError::Refused`] when it refuses either attribute.
pub(crate) fn set_frame(window: WindowHandle, edge: EdgeColour) -> Result<(), FrameError> {
    let hwnd = HWND(std::ptr::with_exposed_provenance_mut(
        window.0.get().cast_unsigned(),
    ));
    let corners = u32::try_from(DWMWCP_ROUND.0).unwrap_or(0);
    set(hwnd, (DWMWA_WINDOW_CORNER_PREFERENCE, "corners"), corners)?;
    set(hwnd, (DWMWA_BORDER_COLOR, "edge colour"), edge.colorref())
}
