//! The end of the Windows session: a hidden top-level window that answers log off and shut
//! down, which the system sends to windows and no longer to the console handler once a process
//! has loaded USER32.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to a Windows window procedure"
)]

use std::io;
use std::sync::OnceLock;
use std::sync::mpsc;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_ENDSESSION,
    WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{PCWSTR, w};

/// The function the window calls when the session ends; set once.
static ON_END: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// The hidden window's class name.
const CLASS: PCWSTR = w!("AurionSessionWatch");

/// The hidden window that hears the session end, held for the process's life.
#[derive(Debug)]
pub struct SessionWatch {
    /// The window's handle as a number, so the value may cross threads.
    window: isize,
}

impl SessionWatch {
    /// Sends the window the end of the session as the system would, and returns once it has
    /// run its stop; for tests.
    #[cfg(test)]
    pub(crate) fn end_session(&self) {
        use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
        let window = HWND(std::ptr::without_provenance_mut(
            self.window.cast_unsigned(),
        ));
        // SAFETY: `window` is this watch's live window; the message carries no pointers.
        unsafe { SendMessageW(window, WM_ENDSESSION, Some(WPARAM(1)), Some(LPARAM(0))) };
    }
}

impl Drop for SessionWatch {
    /// Closes the window, which ends its thread.
    fn drop(&mut self) {
        let window = HWND(std::ptr::without_provenance_mut(
            self.window.cast_unsigned(),
        ));
        // SAFETY: posts a message with no pointers to this watch's window; a window already gone refuses it.
        let posted = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if posted.is_err() {
            debug_assert!(false, "the session window was gone before its watch");
        }
    }
}

/// Answers the system's messages to the hidden window.
///
/// Log off or shut down may go ahead; when the session ends, [`ON_END`] runs before the window
/// returns; a closed window ends its thread's loop; everything else goes to the default
/// procedure.
extern "system" fn procedure(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    match message {
        WM_QUERYENDSESSION => LRESULT(1),
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop, whose window is going.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_ENDSESSION => {
            if wide.0 != 0
                && let Some(stop) = ON_END.get()
            {
                stop();
            }
            LRESULT(0)
        }
        // SAFETY: passes the window's own message on unchanged.
        _ => unsafe { DefWindowProcW(window, message, wide, long) },
    }
}

/// Makes the hidden window on this thread and returns its handle.
///
/// # Errors
///
/// The system's error when the class or the window cannot be made.
fn make_window() -> io::Result<HWND> {
    // SAFETY: asks for this executable's own module handle, which needs no closing.
    let module = unsafe { GetModuleHandleW(PCWSTR::null()) }?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: HINSTANCE(module.0),
        lpszClassName: CLASS,
        ..WNDCLASSW::default()
    };
    // SAFETY: `class` is a filled class whose name is a static string and whose procedure lives forever.
    if unsafe { RegisterClassW(&raw const class) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the class was just registered; the window is top-level, not shown, with no parent or menu.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Aurion"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(HINSTANCE(module.0)),
            None,
        )
    }?;
    Ok(window)
}

/// Runs the window's messages until the window is gone.
fn pump() {
    let mut message = MSG::default();
    // SAFETY: `message` is a writable MSG; no filter, so every message of this thread comes.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: `message` was just filled by GetMessageW.
        unsafe { DispatchMessageW(&raw const message) };
    }
}

/// Calls `stop` when the session ends (log off, shut down), from a hidden top-level window on
/// its own thread; `stop` may block until the process is ready to end, within its own bound.
///
/// # Errors
///
/// [`io::ErrorKind::AlreadyExists`] when a stop function was set before, else the system's
/// error making the thread or the window.
pub fn on_session_end(stop: Box<dyn Fn() + Send + Sync>) -> io::Result<SessionWatch> {
    ON_END
        .set(stop)
        .map_err(|_| io::Error::from(io::ErrorKind::AlreadyExists))?;
    let (made, answer) = mpsc::channel();
    std::thread::Builder::new()
        .name("aurion-session".to_owned())
        .spawn(move || {
            let window = make_window();
            let ready = window.is_ok();
            let sent = made.send(window.map(|window| window.0.addr().cast_signed()));
            if ready && sent.is_ok() {
                pump();
            }
        })?;
    let window = answer
        .recv()
        .map_err(|_| io::Error::other("the session thread ended before its window was made"))??;
    Ok(SessionWatch { window })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    /// Whether the test's stop ran.
    static STOPPED: AtomicBool = AtomicBool::new(false);

    /// Checks that the end of the session runs the stop before the window answers.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_end_of_the_session_runs_the_stop() {
        let watch = on_session_end(Box::new(|| STOPPED.store(true, Ordering::SeqCst))).unwrap();
        assert!(!STOPPED.load(Ordering::SeqCst));
        watch.end_session();
        assert!(STOPPED.load(Ordering::SeqCst));
    }
}
