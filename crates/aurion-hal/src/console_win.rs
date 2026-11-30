//! The Windows console stop handler: Ctrl+C, Ctrl+Break, closing the console, log off and shut
//! down all call one function before the process ends.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to the Windows console control handler"
)]

use std::io;
use std::sync::OnceLock;

use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::core::BOOL;

/// The function the handler calls; set once.
static STOP: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Runs [`STOP`] on the system's handler thread and says the event was handled.
///
/// For a close, log off or shut down event the system ends the process once this returns, so
/// [`STOP`] returns only when what it stops is done, within its own bound.
extern "system" fn on_event(_kind: u32) -> BOOL {
    if let Some(stop) = STOP.get() {
        stop();
    }
    true.into()
}

/// Calls `stop` when the console asks the process to end; it may block until the process is
/// ready to end, within its own bound.
///
/// # Errors
///
/// [`io::ErrorKind::AlreadyExists`] when a stop function was set before, else the system's
/// error installing the handler.
pub fn on_console_stop(stop: Box<dyn Fn() + Send + Sync>) -> io::Result<()> {
    STOP.set(stop)
        .map_err(|_| io::Error::from(io::ErrorKind::AlreadyExists))?;
    // SAFETY: `on_event` is a handler with the signature the system calls, valid for the process.
    unsafe { SetConsoleCtrlHandler(Some(on_event), true) }.map_err(io::Error::from)
}
