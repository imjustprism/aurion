//! Overlapped I/O with a time limit: one transfer at a time on a handle, cancelled when it
//! takes too long.
//!
//! The `OVERLAPPED` block and the buffer the OS reads or writes live in one box. When a
//! cancelled transfer does not finish within [`CANCEL_WAIT`], the OS may still touch them, so
//! the box is leaked rather than freed and every later transfer is refused.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to Windows overlapped I/O"
)]

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::Duration;

use windows::Win32::Foundation::{
    ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, WAIT_TIMEOUT,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResultEx, OVERLAPPED};
use windows::Win32::System::Threading::CreateEventW;
use windows::core::{HRESULT, PCWSTR};

/// How long a cancelled transfer may take to finish before its buffer is given up.
const CANCEL_WAIT: Duration = Duration::from_secs(1);

/// Why a transfer did not finish.
#[derive(Debug)]
pub(crate) enum Stalled {
    /// The OS reported a failure.
    Os(io::Error),
    /// It did not finish in time and was cancelled.
    TimedOut,
    /// An earlier transfer never finished its cancel, so this handle takes no more.
    Abandoned,
}

/// The `OVERLAPPED` block, its event and the transfer buffer, at one address for the whole
/// transfer.
struct Block {
    /// The block the OS tracks the transfer in.
    overlapped: OVERLAPPED,
    /// The manual-reset event the OS signals when the transfer ends.
    event: OwnedHandle,
    /// The bytes written from, or read into.
    buf: Vec<u8>,
}

// SAFETY: the OVERLAPPED's only handle is the event this block owns, and no transfer is in flight outside `Overlapped::run`, which waits for its end or leaks the block; so the block may move to another thread.
unsafe impl Send for Block {}

impl std::fmt::Debug for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Block")
            .field("buf", &self.buf.len())
            .finish_non_exhaustive()
    }
}

/// One transfer slot on a handle; `None` once a transfer was abandoned.
#[derive(Debug)]
pub(crate) struct Overlapped(Option<Box<Block>>);

/// Returns `time` in whole milliseconds for a Win32 wait, held below `INFINITE`.
fn millis(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).map_or(u32::MAX - 1, |ms| ms.min(u32::MAX - 1))
}

/// Returns whether `error` is the Win32 error `code`.
fn is(error: &windows::core::Error, code: u32) -> bool {
    error.code() == HRESULT::from_win32(code)
}

impl Overlapped {
    /// Returns a slot whose buffer holds `capacity` bytes before it grows.
    ///
    /// # Errors
    ///
    /// The OS error when no event can be made.
    pub(crate) fn new(capacity: usize) -> io::Result<Self> {
        // SAFETY: no security attributes and no name; the call only creates an event.
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }?;
        // SAFETY: CreateEventW just returned this valid handle, and nothing else owns it.
        let event = unsafe { OwnedHandle::from_raw_handle(event.0) };
        Ok(Self(Some(Box::new(Block {
            overlapped: OVERLAPPED::default(),
            event,
            buf: Vec::with_capacity(capacity),
        }))))
    }

    /// Returns the transfer buffer, to fill before a write or read after a read; `None` once
    /// abandoned.
    pub(crate) fn buf(&mut self) -> Option<&mut Vec<u8>> {
        self.0.as_mut().map(|block| &mut block.buf)
    }

    /// Starts one transfer with `start` and waits up to `wait` for it; returns the bytes it
    /// moved.
    ///
    /// A start that fails with `ERROR_PIPE_CONNECTED` started nothing: a client connected to a
    /// pipe before the wait for one began, so it is done at once.
    ///
    /// # Safety
    ///
    /// `start` must start at most one overlapped transfer on `handle`, using only the buffer
    /// and the `OVERLAPPED` pointer it is given, and `handle` must stay open until this
    /// returns.
    ///
    /// # Errors
    ///
    /// [`Stalled::Os`] when the transfer fails, [`Stalled::TimedOut`] when it was cancelled,
    /// [`Stalled::Abandoned`] after an earlier cancel never finished.
    pub(crate) unsafe fn run(
        &mut self,
        handle: HANDLE,
        wait: Duration,
        start: impl FnOnce(&mut Vec<u8>, *mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> Result<u32, Stalled> {
        let block = self.0.as_mut().ok_or(Stalled::Abandoned)?;
        block.overlapped = OVERLAPPED {
            hEvent: HANDLE(block.event.as_raw_handle()),
            ..OVERLAPPED::default()
        };
        match start(&mut block.buf, &raw mut block.overlapped) {
            Err(error) if is(&error, ERROR_PIPE_CONNECTED.0) => return Ok(0),
            Err(error) if !is(&error, ERROR_IO_PENDING.0) => {
                return Err(Stalled::Os(error.into()));
            }
            Ok(()) | Err(_) => {}
        }
        let mut moved = 0_u32;
        // SAFETY: the block holds the transfer's OVERLAPPED and outlives the wait; `handle` is open.
        let waited = unsafe {
            GetOverlappedResultEx(
                handle,
                &raw const block.overlapped,
                &raw mut moved,
                millis(wait),
                false,
            )
        };
        match waited {
            Ok(()) => return Ok(moved),
            Err(error) if !is(&error, WAIT_TIMEOUT.0) && !is(&error, ERROR_IO_INCOMPLETE.0) => {
                return Err(Stalled::Os(error.into()));
            }
            Err(_) => {}
        }
        // SAFETY: cancels only the transfer this block tracks, on the handle it was started on.
        let cancelled = unsafe { CancelIoEx(handle, Some(&raw const block.overlapped)) };
        // SAFETY: as for the first wait.
        let ended = unsafe {
            GetOverlappedResultEx(
                handle,
                &raw const block.overlapped,
                &raw mut moved,
                millis(CANCEL_WAIT),
                false,
            )
        };
        match (cancelled, ended) {
            (_, Ok(())) => Ok(moved),
            (_, Err(error)) if is(&error, WAIT_TIMEOUT.0) || is(&error, ERROR_IO_INCOMPLETE.0) => {
                if let Some(stuck) = self.0.take() {
                    Box::leak(stuck);
                }
                Err(Stalled::TimedOut)
            }
            (_, Err(_)) => Err(Stalled::TimedOut),
        }
    }
}
