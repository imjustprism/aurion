//! The Windows named pipe the service and its clients talk over: one name per user, opened only
//! by that user, never from another machine.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to Windows named pipes and security descriptors"
)]

use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::Duration;

use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_MODE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HRESULT, PCWSTR, PWSTR};

use crate::overlapped::{Overlapped, Stalled};
use crate::pipe::{PIPE_PREFIX, PipeError};

/// Clients that left before their connect was taken, in a row, that one accept clears before
/// it reports no client.
const EARLY_LEAVERS: usize = 4;
/// The bytes the pipe buffers each way.
const PIPE_BUFFER: u32 = 64 * 1024;
/// The most bytes one read or write moves.
const CHUNK: usize = 64 * 1024;
/// The most bytes of the user's token information read.
const MAX_TOKEN_USER: u32 = 1024;
/// How long a stream's reads and writes wait unless told otherwise.
const STREAM_WAIT: Duration = Duration::from_secs(1);

/// Returns whether `error` is the Win32 error `code`.
fn is(error: &windows::core::Error, code: u32) -> bool {
    error.code() == HRESULT::from_win32(code)
}

/// Returns the current user's SID as text, such as `S-1-5-21-...`.
///
/// # Errors
///
/// [`PipeError::User`] when the token or its user cannot be read.
fn user_sid() -> Result<String, PipeError> {
    let mut token = HANDLE::default();
    // SAFETY: returns this process's pseudo handle, which needs no closing.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: `process` is this process; `token` is a writable slot.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) }
        .map_err(|error| PipeError::User(error.into()))?;
    // SAFETY: OpenProcessToken just returned this handle, and nothing else owns it.
    let token = unsafe { OwnedHandle::from_raw_handle(token.0) };
    let mut words = [0_u64; 128];
    let mut used = 0_u32;
    // SAFETY: `words` is writable for MAX_TOKEN_USER bytes (128 x 8), aligned for TOKEN_USER.
    unsafe {
        GetTokenInformation(
            HANDLE(token.as_raw_handle()),
            TokenUser,
            Some(words.as_mut_ptr().cast()),
            MAX_TOKEN_USER,
            &raw mut used,
        )
    }
    .map_err(|error| PipeError::User(error.into()))?;
    // SAFETY: GetTokenInformation filled `words` with a TOKEN_USER, whose SID points inside it.
    let sid = unsafe { words.as_ptr().cast::<TOKEN_USER>().read() }
        .User
        .Sid;
    let mut text = PWSTR::null();
    // SAFETY: `sid` is a valid SID while `words` lives; `text` is a writable slot.
    unsafe { ConvertSidToStringSidW(sid, &raw mut text) }
        .map_err(|error| PipeError::User(error.into()))?;
    // SAFETY: ConvertSidToStringSidW returned a NUL-terminated string it allocated.
    let owned = unsafe { text.to_string() };
    // SAFETY: the string came from LocalAlloc in ConvertSidToStringSidW and is freed once.
    let freed = unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    debug_assert!(freed.0.is_null(), "LocalFree refused the SID text");
    owned.map_err(|_| PipeError::User(io::ErrorKind::InvalidData.into()))
}

/// Returns `text` as NUL-terminated UTF-16.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Returns this user's pipe name and SID.
///
/// # Errors
///
/// [`PipeError::User`] when the user cannot be read.
fn this_user() -> Result<(Vec<u16>, String), PipeError> {
    let sid = user_sid()?;
    Ok((wide(&format!("{PIPE_PREFIX}{sid}")), sid))
}

/// A security descriptor that grants everything to one user and nothing to anyone else.
#[derive(Debug)]
struct OwnerOnly(PSECURITY_DESCRIPTOR);

impl OwnerOnly {
    /// Returns the descriptor for the user `sid`, with a protected DACL of one ACE.
    ///
    /// # Errors
    ///
    /// [`PipeError::Security`] when the system refuses to build it.
    fn new(sid: &str) -> Result<Self, PipeError> {
        let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is NUL-terminated and outlives the call; `descriptor` is a writable slot.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &raw mut descriptor,
                None,
            )
        }
        .map_err(|error| PipeError::Security(error.into()))?;
        Ok(Self(descriptor))
    }
}

// SAFETY: the descriptor is a buffer this value alone owns and frees; nothing in it belongs to a thread.
unsafe impl Send for OwnerOnly {}

impl Drop for OwnerOnly {
    fn drop(&mut self) {
        // SAFETY: the descriptor came from LocalAlloc in the conversion and is freed once, here.
        let freed = unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
        debug_assert!(
            freed.0.is_null(),
            "LocalFree refused the security descriptor"
        );
    }
}

/// The service's end: makes pipe instances and waits for clients on them.
#[derive(Debug)]
pub struct PipeListener {
    /// The pipe's name, NUL-terminated.
    name: Vec<u16>,
    /// Who may open it.
    security: OwnerOnly,
    /// The instance waiting for the next client.
    waiting: OwnedHandle,
    /// The transfer slot the connect waits in.
    io: Overlapped,
    /// The most instances at once: the clients served plus the one waiting.
    instances: u32,
}

impl PipeListener {
    /// Makes this user's pipe for up to `clients` clients at once; fails when another process
    /// already serves the name.
    ///
    /// # Errors
    ///
    /// [`PipeError::InUse`] when the name is taken, else the error reading the user, building
    /// the descriptor or making the pipe.
    pub fn bind(clients: u32) -> Result<Self, PipeError> {
        let (name, sid) = this_user()?;
        Self::bind_as(name, &sid, clients)
    }

    /// Makes the pipe `name`, open only to the user `sid`.
    ///
    /// # Errors
    ///
    /// As [`PipeListener::bind`].
    fn bind_as(name: Vec<u16>, sid: &str, clients: u32) -> Result<Self, PipeError> {
        let security = OwnerOnly::new(sid)?;
        let instances = clients.saturating_add(1);
        let waiting = instance(&name, &security, (Instance::First, instances))?;
        let io = Overlapped::new(0).map_err(PipeError::Create)?;
        Ok(Self {
            name,
            security,
            waiting,
            io,
            instances,
        })
    }

    /// Waits up to `wait` for a client; returns it, or `None` when none came.
    ///
    /// # Errors
    ///
    /// A client that connected and left before the wait began leaves the instance broken; it
    /// is disconnected and the wait reports no client, so the next one is taken.
    ///
    /// # Errors
    ///
    /// [`PipeError::Accept`] when the wait fails otherwise (the instance is disconnected and
    /// ready again), [`PipeError::Create`] when the next instance cannot be made,
    /// [`PipeError::Abandoned`] once a cancelled wait never ended.
    pub fn accept(&mut self, wait: Duration) -> Result<Option<PipeStream>, PipeError> {
        let handle = HANDLE(self.waiting.as_raw_handle());
        let mut tries = 0;
        loop {
            let start = |_: &mut Vec<u8>, block| {
                // SAFETY: `block` lives in the slot until the connect ends; `handle` is the waiting instance.
                unsafe { ConnectNamedPipe(handle, Some(block)) }
            };
            // SAFETY: `start` begins one connect on `handle`, which `self` keeps open.
            let error = match unsafe { self.io.run(handle, wait, start) } {
                Ok(_) => break,
                Err(Stalled::TimedOut) => return Ok(None),
                Err(Stalled::Abandoned) => return Err(PipeError::Abandoned),
                Err(Stalled::Os(error)) => error,
            };
            // SAFETY: `handle` is the waiting instance, which `self` keeps open.
            let reset = unsafe { DisconnectNamedPipe(handle) };
            let left = [ERROR_NO_DATA, ERROR_BROKEN_PIPE]
                .iter()
                .any(|code| error.raw_os_error() == Some(HRESULT::from_win32(code.0).0));
            tries += 1;
            match reset {
                Ok(()) if left && tries < EARLY_LEAVERS => {}
                Ok(()) if left => return Ok(None),
                Ok(()) | Err(_) => return Err(PipeError::Accept(error)),
            }
        }
        let next = instance(&self.name, &self.security, (Instance::Next, self.instances))?;
        let connected = std::mem::replace(&mut self.waiting, next);
        PipeStream::new(connected).map(Some)
    }
}

/// Whether an instance is the pipe's first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Instance {
    /// The first: fails when another process made the name already.
    First,
    /// A later one of this process's pipe.
    Next,
}

/// Makes one instance of the pipe `name`, open only to the user `security` names, refusing
/// remote clients, of at most `instances` at once.
///
/// # Errors
///
/// [`PipeError::InUse`] when the first instance's name is taken, [`PipeError::Create`] when
/// the system refuses otherwise.
fn instance(
    name: &[u16],
    security: &OwnerOnly,
    (which, instances): (Instance, u32),
) -> Result<OwnedHandle, PipeError> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
        lpSecurityDescriptor: security.0.0,
        bInheritHandle: false.into(),
    };
    let first = match which {
        Instance::First => FILE_FLAG_FIRST_PIPE_INSTANCE,
        Instance::Next => windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
    };
    // SAFETY: `name` is NUL-terminated and `attributes` points at a live descriptor; both outlive the call.
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            instances,
            PIPE_BUFFER,
            PIPE_BUFFER,
            0,
            Some(&raw const attributes),
        )
    };
    if handle.is_invalid() {
        let error = io::Error::last_os_error();
        let denied = i32::try_from(ERROR_ACCESS_DENIED.0).ok();
        return Err(match which {
            Instance::First if error.raw_os_error() == denied => PipeError::InUse,
            Instance::First | Instance::Next => PipeError::Create(error),
        });
    }
    // SAFETY: CreateNamedPipeW just returned this valid handle, and nothing else owns it.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

/// One end of a connected pipe; reads and writes wait at most a set time each.
#[derive(Debug)]
pub struct PipeStream {
    /// The pipe, opened for overlapped I/O.
    handle: OwnedHandle,
    /// The slot reads wait in.
    reading: Overlapped,
    /// The slot writes wait in.
    writing: Overlapped,
    /// How long one read or write may take.
    wait: Duration,
}

impl PipeStream {
    /// Returns a stream over the connected pipe `handle`.
    ///
    /// # Errors
    ///
    /// [`PipeError::Create`] when no transfer slot can be made.
    fn new(handle: OwnedHandle) -> Result<Self, PipeError> {
        Ok(Self {
            handle,
            reading: Overlapped::new(CHUNK).map_err(PipeError::Create)?,
            writing: Overlapped::new(CHUNK).map_err(PipeError::Create)?,
            wait: STREAM_WAIT,
        })
    }

    /// Opens this user's pipe as a client, waiting up to `wait` for a free instance.
    ///
    /// The client asks for identification only, so the server can tell who it is but cannot
    /// act as it.
    ///
    /// # Errors
    ///
    /// [`PipeError::NotRunning`] when no service serves the pipe, [`PipeError::Busy`] when no
    /// instance came free in time, else the error reading the user or opening the pipe.
    pub fn connect(wait: Duration) -> Result<Self, PipeError> {
        let (name, _) = this_user()?;
        Self::connect_to(&name, wait)
    }

    /// Opens the pipe `name` as a client, as [`PipeStream::connect`] does.
    ///
    /// # Errors
    ///
    /// As [`PipeStream::connect`].
    fn connect_to(name: &[u16], wait: Duration) -> Result<Self, PipeError> {
        let open = || {
            // SAFETY: `name` is NUL-terminated and outlives the call.
            unsafe {
                CreateFileW(
                    PCWSTR(name.as_ptr()),
                    GENERIC_READ.0 | GENERIC_WRITE.0,
                    FILE_SHARE_MODE(0),
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    None,
                )
            }
        };
        let opened = match open() {
            Err(error) if is(&error, ERROR_PIPE_BUSY.0) => {
                let ms = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX - 1);
                // SAFETY: `name` is NUL-terminated and outlives the call.
                let freed = unsafe { WaitNamedPipeW(PCWSTR(name.as_ptr()), ms) };
                if !freed.as_bool() {
                    return Err(PipeError::Busy);
                }
                open()
            }
            other => other,
        };
        let handle = opened.map_err(|error| {
            if is(&error, ERROR_FILE_NOT_FOUND.0) {
                PipeError::NotRunning
            } else {
                PipeError::Connect(error.into())
            }
        })?;
        // SAFETY: CreateFileW just returned this valid handle, and nothing else owns it.
        Self::new(unsafe { OwnedHandle::from_raw_handle(handle.0) })
    }

    /// Sets how long one read or write may wait.
    pub const fn set_wait(&mut self, wait: Duration) {
        self.wait = wait;
    }
}

/// Returns `stalled` as an I/O error: a timeout as [`io::ErrorKind::TimedOut`].
fn io_error(stalled: Stalled) -> io::Error {
    match stalled {
        Stalled::Os(error) => error,
        Stalled::TimedOut => io::ErrorKind::TimedOut.into(),
        Stalled::Abandoned => io::Error::other("the pipe stopped answering and was given up"),
    }
}

impl Read for PipeStream {
    /// Reads what has arrived, waiting up to the set time; 0 when the other end closed.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let want = buf.len().min(CHUNK);
        let handle = HANDLE(self.handle.as_raw_handle());
        let start = |slot: &mut Vec<u8>, block| {
            slot.resize(want, 0);
            // SAFETY: `slot` and `block` live in the transfer slot until the read ends.
            unsafe { ReadFile(handle, Some(slot), None, Some(block)) }
        };
        // SAFETY: `start` begins one read on `handle`, which `self` keeps open.
        let read = unsafe { self.reading.run(handle, self.wait, start) };
        let read = match read {
            Ok(read) => usize::try_from(read).unwrap_or(0).min(want),
            Err(Stalled::Os(error))
                if error.raw_os_error() == Some(HRESULT::from_win32(ERROR_BROKEN_PIPE.0).0) =>
            {
                return Ok(0);
            }
            Err(stalled) => return Err(io_error(stalled)),
        };
        let got = self
            .reading
            .buf()
            .and_then(|slot| slot.get(..read))
            .unwrap_or_default();
        let into = buf.get_mut(..got.len()).unwrap_or_default();
        into.copy_from_slice(got);
        Ok(into.len())
    }
}

impl Write for PipeStream {
    /// Writes as much of `buf` as one transfer takes, waiting up to the set time.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let part = buf.get(..buf.len().min(CHUNK)).unwrap_or_default();
        let handle = HANDLE(self.handle.as_raw_handle());
        let start = |slot: &mut Vec<u8>, block| {
            slot.clear();
            slot.extend_from_slice(part);
            // SAFETY: `slot` and `block` live in the transfer slot until the write ends.
            unsafe { WriteFile(handle, Some(slot), None, Some(block)) }
        };
        // SAFETY: `start` begins one write on `handle`, which `self` keeps open.
        let written = unsafe { self.writing.run(handle, self.wait, start) }.map_err(io_error)?;
        Ok(usize::try_from(written).unwrap_or(0).min(part.len()))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a pipe name of this user's that no service uses, for test `test`.
    ///
    /// # Panics
    ///
    /// When the user cannot be read.
    fn test_pipe(test: &str) -> (Vec<u16>, String) {
        let sid = user_sid().unwrap();
        let name = format!("{PIPE_PREFIX}{sid}-test-{test}-{}", std::process::id());
        (wide(&name), sid)
    }

    /// Checks a whole exchange over a real pipe: a client connects, bytes go both ways, a quiet
    /// pipe times out, a second server on the name is refused, and a closed end reads as 0.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_client_and_the_server_talk() {
        let (name, sid) = test_pipe("talk");
        let mut listener = PipeListener::bind_as(name.clone(), &sid, 4).unwrap();
        assert!(matches!(
            PipeListener::bind_as(name.clone(), &sid, 4),
            Err(PipeError::InUse)
        ));
        assert!(
            listener
                .accept(Duration::from_millis(10))
                .unwrap()
                .is_none()
        );
        let mut client = PipeStream::connect_to(&name, Duration::from_secs(1)).unwrap();
        let mut server = listener.accept(Duration::from_secs(1)).unwrap().unwrap();
        client.write_all(&[1, 2, 3]).unwrap();
        let mut got = [0; 3];
        server.read_exact(&mut got).unwrap();
        assert_eq!(got, [1, 2, 3]);
        server.write_all(&[9]).unwrap();
        let mut one = [0; 1];
        client.read_exact(&mut one).unwrap();
        assert_eq!(one, [9]);
        server.set_wait(Duration::from_millis(20));
        assert_eq!(
            server.read(&mut got).map_err(|error| error.kind()),
            Err(io::ErrorKind::TimedOut)
        );
        drop(client);
        assert_eq!(server.read(&mut got).unwrap(), 0);
    }

    /// Checks that a client that connects and leaves before the wait for it does not break
    /// the pipe: the wait reports no client, and the next client is taken.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_client_that_left_early_breaks_nothing() {
        let (name, sid) = test_pipe("early");
        let mut listener = PipeListener::bind_as(name.clone(), &sid, 4).unwrap();
        let left = PipeStream::connect_to(&name, Duration::from_secs(1)).unwrap();
        drop(left);
        let none = listener.accept(Duration::from_millis(100)).unwrap();
        assert!(none.is_none(), "the early client is cleared, not taken");
        let mut next = PipeStream::connect_to(&name, Duration::from_secs(1)).unwrap();
        let taken = listener.accept(Duration::from_secs(1)).unwrap();
        let mut served = taken.unwrap();
        served.write_all(&[7]).unwrap();
        let mut back = [0; 1];
        next.read_exact(&mut back).unwrap();
        assert_eq!(back, [7]);
    }

    /// Checks that a client finds no service on a name nobody serves.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn no_server_is_not_running() {
        let (name, _) = test_pipe("none");
        assert!(matches!(
            PipeStream::connect_to(&name, Duration::from_millis(10)),
            Err(PipeError::NotRunning)
        ));
    }
}
