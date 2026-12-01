//! The pipe the service and its clients talk over, and the process and console calls around it.
//!
//! On Windows the pipe is `\\.\pipe\aurion-` followed by the user's SID: only that user may
//! open it, and clients on other machines are refused. Other platforms have no backend yet;
//! every call returns [`PipeError::Unsupported`].

use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use thiserror::Error;

/// The pipe name before the user's SID.
pub(crate) const PIPE_PREFIX: &str = r"\\.\pipe\aurion-";

/// Why the pipe could not be made, opened or waited on.
#[derive(Debug, Error)]
pub enum PipeError {
    /// This platform has no pipe backend yet.
    #[error("the service pipe is not implemented on this platform")]
    Unsupported,
    /// The current user could not be read from the process token.
    #[error("reading the current user failed: {0}")]
    User(io::Error),
    /// The pipe's security descriptor could not be built.
    #[error("building the pipe's security failed: {0}")]
    Security(io::Error),
    /// Another process already serves this user's pipe.
    #[error("another process already serves the pipe")]
    InUse,
    /// The system would not make a pipe instance.
    #[error("making the pipe failed: {0}")]
    Create(io::Error),
    /// Waiting for a client failed.
    #[error("waiting for a client failed: {0}")]
    Accept(io::Error),
    /// No process serves this user's pipe.
    #[error("the service is not running")]
    NotRunning,
    /// Every instance of the pipe stayed busy.
    #[error("the service is busy")]
    Busy,
    /// Opening the pipe failed for another reason.
    #[error("opening the pipe failed: {0}")]
    Connect(io::Error),
    /// A cancelled wait never ended, so the pipe takes no more.
    #[error("the pipe stopped answering and was given up")]
    Abandoned,
}

#[cfg(windows)]
pub use crate::pipe_win::{PipeListener, PipeStream};

/// Why the machine-wide claim on the devices was not taken.
#[derive(Debug, Error)]
pub enum ClaimError {
    /// Another Aurion service, of this or another user, holds it and drives the devices.
    #[error("another Aurion service drives the devices")]
    Held,
    /// The system refused for another reason.
    #[error("taking the device claim failed: {0}")]
    Os(io::Error),
    /// This platform has no claim yet.
    #[error("the device claim is not implemented on this platform")]
    Unsupported,
}

#[cfg(windows)]
pub use crate::claim_win::DeviceClaim;

/// Takes the machine-wide claim on the devices, which one service holds at a time whatever
/// user runs it; the claim is held while the value lives.
///
/// # Errors
///
/// [`ClaimError::Held`] when another service holds it, [`ClaimError::Os`] when the system
/// refuses.
#[cfg(windows)]
pub fn claim_devices() -> Result<DeviceClaim, ClaimError> {
    crate::claim_win::claim_named(crate::claim_win::CLAIM_NAME)
}

/// The claim on the devices; never taken on this platform.
#[cfg(not(windows))]
#[derive(Debug)]
pub struct DeviceClaim(());

/// Fails: this platform has no claim yet.
///
/// # Errors
///
/// Always [`ClaimError::Unsupported`].
#[cfg(not(windows))]
pub fn claim_devices() -> Result<DeviceClaim, ClaimError> {
    Err(ClaimError::Unsupported)
}

/// Starts `program` with no window and no standard streams, and does not wait for it.
///
/// # Errors
///
/// The system's error when it cannot start.
pub fn spawn_hidden(program: &Path) -> io::Result<()> {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0)
    };
    command.spawn().map(drop)
}

/// The no-backend stand-ins for platforms without a pipe yet.
#[cfg(not(windows))]
mod unsupported {
    use std::io::{self, Read, Write};
    use std::time::Duration;

    use super::PipeError;

    /// The service's end of the pipe; never made on this platform.
    #[derive(Debug)]
    pub struct PipeListener(());

    impl PipeListener {
        /// Always fails on this platform.
        ///
        /// # Errors
        ///
        /// Always [`PipeError::Unsupported`].
        pub fn bind(_: u32) -> Result<Self, PipeError> {
            Err(PipeError::Unsupported)
        }

        /// Always fails on this platform.
        ///
        /// # Errors
        ///
        /// Always [`PipeError::Unsupported`].
        pub fn accept(&mut self, _: Duration) -> Result<Option<PipeStream>, PipeError> {
            Err(PipeError::Unsupported)
        }
    }

    /// A client's end of the pipe; never made on this platform.
    #[derive(Debug)]
    pub struct PipeStream(());

    impl PipeStream {
        /// Always fails on this platform.
        ///
        /// # Errors
        ///
        /// Always [`PipeError::Unsupported`].
        pub fn connect(_: Duration) -> Result<Self, PipeError> {
            Err(PipeError::Unsupported)
        }

        /// Does nothing on this platform.
        pub const fn set_wait(&mut self, _: Duration) {}
    }

    impl Read for PipeStream {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    impl Write for PipeStream {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::Unsupported.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }
}

#[cfg(not(windows))]
pub use unsupported::{PipeListener, PipeStream};

#[cfg(windows)]
pub use crate::console_win::on_console_stop;
#[cfg(windows)]
pub use crate::session_win::{SessionWatch, on_session_end};

/// The session watch; never made on this platform.
#[cfg(not(windows))]
#[derive(Debug)]
pub struct SessionWatch(());

/// Fails: this platform has no session watch yet.
///
/// # Errors
///
/// Always [`io::ErrorKind::Unsupported`].
#[cfg(not(windows))]
pub fn on_session_end(_: Box<dyn Fn() + Send + Sync>) -> io::Result<SessionWatch> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Fails: this platform has no console stop handler yet.
///
/// # Errors
///
/// Always [`io::ErrorKind::Unsupported`].
#[cfg(not(windows))]
pub fn on_console_stop(_: Box<dyn Fn() + Send + Sync>) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
