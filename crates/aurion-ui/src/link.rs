//! The threads of the app's link to the lighting service: one sends the window's commands and
//! rescans on a control connection, one follows the state on a second connection.
//!
//! When no service runs, the link starts `aurion-service` from beside the app and tries again
//! for a while. The control connection says hello when it has had nothing to send for a while,
//! so the service does not let it go. The watch ends with its window.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use aurion_hal::pacing::{Stopwatch, settle};
use aurion_hal::pipe::{PipeError, PipeStream, spawn_hidden};
use aurion_proto::wire::{Deadline, MAX_REPLY, MAX_REQUEST, WireError, read_frame, write_frame};
use aurion_proto::{Command, CommandError, DeviceList, Refusal, Reply, Request, StateVersion};

/// How long the link keeps trying to reach a service it started.
const CONNECT_WAIT: Duration = Duration::from_secs(10);
/// How long it waits between tries.
const RETRY: Duration = Duration::from_millis(250);
/// How long a connect waits for a busy pipe.
const BUSY_WAIT: Duration = Duration::from_secs(1);
/// How long one read or write on the pipe waits.
const STREAM_WAIT: Duration = Duration::from_secs(1);
/// How long a reply may take to arrive whole once its first byte has come.
const FRAME_WAIT: Duration = Duration::from_secs(5);
/// How long a reply may take; past the service's longest watch, 15 s.
const REPLY_WAIT: Duration = Duration::from_secs(25);
/// How long the control connection may have nothing to send before it says hello, well inside
/// the minute the service lets a quiet client stay.
const KEEPALIVE: Duration = Duration::from_secs(20);

/// Where the devices the window shows come from, and how that is going.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    /// The sample devices, with no service; for working on the window.
    Samples,
    /// Reaching the service, or starting it.
    Connecting,
    /// The devices are the service's.
    Connected,
    /// The service could not be reached, for this reason.
    Failed(String),
}

/// What the window asks of the service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// Apply a command the window applied already.
    Apply(Command),
    /// Look for devices again and drive again the ones lost.
    Rescan,
}

/// Why the link to the service ended.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LinkError {
    /// The service or a thread could not be started.
    #[error("the service could not be started: {0}")]
    Start(io::Error),
    /// The service did not come up in time after it was started.
    #[error("the service did not start in time")]
    NotStarted,
    /// The pipe failed.
    #[error(transparent)]
    Pipe(#[from] PipeError),
    /// A frame did not go or come.
    #[error("the connection failed: {0}")]
    Wire(#[from] WireError),
    /// The service did not answer in time.
    #[error("the service did not answer in time")]
    NoAnswer,
    /// The service refused the request.
    #[error(transparent)]
    Refused(Refusal),
    /// The service answered with something that does not answer the request.
    #[error("the service answered out of turn")]
    OutOfTurn,
}

/// What the link threads tell the window.
#[derive(Debug)]
pub(crate) enum Event {
    /// The service's state at a version.
    State(StateVersion, DeviceList),
    /// The service took an ask; its state is now at this version.
    Applied(StateVersion),
    /// The service refused a command the window had applied.
    Refused(CommandError),
    /// How the link is going.
    Link(Link),
}

/// Returns the service's program beside this one.
fn service_program() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = format!("aurion-service{}", std::env::consts::EXE_SUFFIX);
    Some(exe.parent()?.join(name))
}

/// Sends `request` and waits up to [`REPLY_WAIT`] for its reply.
///
/// # Errors
///
/// [`LinkError::Wire`] when a frame fails, [`LinkError::NoAnswer`] when the reply is late.
pub(crate) fn ask<S: Read + Write>(stream: &mut S, request: &Request) -> Result<Reply, LinkError> {
    write_frame(stream, &request.encode(), MAX_REQUEST)?;
    let clock = Stopwatch::start();
    let elapsed = || clock.elapsed();
    let deadline = Deadline {
        within: FRAME_WAIT,
        clock: &elapsed,
    };
    loop {
        match read_frame(stream, MAX_REPLY, deadline) {
            Ok(frame) => return Ok(Reply::decode(&frame)?),
            Err(WireError::Idle) if clock.elapsed() < REPLY_WAIT => {}
            Err(WireError::Idle) => return Err(LinkError::NoAnswer),
            Err(other) => return Err(other.into()),
        }
    }
}

/// Returns `reply` when it is the one `want` takes, else why not.
///
/// # Errors
///
/// [`LinkError::Refused`] for a refusal, [`LinkError::OutOfTurn`] for any other reply.
fn expect<T>(reply: Reply, want: impl FnOnce(Reply) -> Result<T, Reply>) -> Result<T, LinkError> {
    want(reply).map_err(|other| match other {
        Reply::Refusal(refusal) => LinkError::Refused(refusal),
        Reply::Welcome
        | Reply::State { .. }
        | Reply::Applied { .. }
        | Reply::Refused(_)
        | Reply::Stopping => LinkError::OutOfTurn,
    })
}

/// Returns the state a reply carries.
///
/// # Errors
///
/// [`LinkError::Refused`] or [`LinkError::OutOfTurn`] for any other reply.
fn state(reply: Reply) -> Result<(StateVersion, DeviceList), LinkError> {
    expect(reply, |reply| match reply {
        Reply::State { version, devices } => Ok((version, devices)),
        other @ (Reply::Welcome
        | Reply::Applied { .. }
        | Reply::Refused(_)
        | Reply::Refusal(_)
        | Reply::Stopping) => Err(other),
    })
}

/// Says hello on `stream`.
///
/// # Errors
///
/// [`LinkError`] when the hello fails or is refused.
fn hello<S: Read + Write>(stream: &mut S) -> Result<(), LinkError> {
    expect(ask(stream, &Request::Hello)?, |reply| match reply {
        Reply::Welcome => Ok(()),
        other @ (Reply::State { .. }
        | Reply::Applied { .. }
        | Reply::Refused(_)
        | Reply::Refusal(_)
        | Reply::Stopping) => Err(other),
    })
}

/// Opens a connection to the service and says hello; starts `program` once when no service
/// runs, then tries again for up to [`CONNECT_WAIT`].
///
/// # Errors
///
/// [`LinkError`] when the service cannot be started or reached, or refuses the hello.
fn open(program: Option<&Path>) -> Result<PipeStream, LinkError> {
    let clock = Stopwatch::start();
    let mut started = false;
    loop {
        match PipeStream::connect(BUSY_WAIT) {
            Ok(mut stream) => {
                stream.set_wait(STREAM_WAIT);
                hello(&mut stream)?;
                return Ok(stream);
            }
            Err(PipeError::NotRunning) if !started => {
                let program = program.ok_or(LinkError::Pipe(PipeError::NotRunning))?;
                spawn_hidden(program).map_err(LinkError::Start)?;
                started = true;
            }
            Err(PipeError::NotRunning) if clock.elapsed() < CONNECT_WAIT => settle(RETRY),
            Err(PipeError::NotRunning) => return Err(LinkError::NotStarted),
            Err(other) => return Err(other.into()),
        }
    }
}

/// Follows the service's state on `stream` from `since`, telling `events` of each new one;
/// ends once the window has gone, after the reply in hand.
///
/// # Errors
///
/// [`LinkError`] when the connection fails.
pub(crate) fn watch<S: Read + Write>(
    stream: &mut S,
    mut since: StateVersion,
    events: &async_channel::Sender<Event>,
) -> Result<(), LinkError> {
    loop {
        let (version, devices) = state(ask(stream, &Request::Watch { since })?)?;
        if version != since {
            since = version;
            if events
                .send_blocking(Event::State(version, devices))
                .is_err()
            {
                return Ok(());
            }
        }
        if events.is_closed() {
            return Ok(());
        }
    }
}

/// Sends `ask` on `control` and tells `events` how it went.
///
/// # Errors
///
/// [`LinkError`] when the connection fails or the service answers out of turn.
fn send(
    control: &mut PipeStream,
    ask: Ask,
    (events, pending): (&async_channel::Sender<Event>, &AtomicUsize),
) -> Result<bool, LinkError> {
    let (request, counted) = match ask {
        Ask::Apply(command) => (Request::Apply(command), true),
        Ask::Rescan => (Request::Rescan, false),
    };
    let reply = self::ask(control, &request)?;
    if counted {
        pending.fetch_sub(1, Ordering::AcqRel);
    }
    let event = expect(reply, |reply| match reply {
        Reply::Applied { version } => Ok(Event::Applied(version)),
        Reply::Refused(error) => Ok(Event::Refused(error)),
        other @ (Reply::Welcome | Reply::State { .. } | Reply::Refusal(_) | Reply::Stopping) => {
            Err(other)
        }
    })?;
    Ok(events.send_blocking(event).is_ok())
}

/// Reaches the service, sends its state and starts the watch, then sends each ask until the
/// window drops its end, saying hello when quiet for [`KEEPALIVE`].
///
/// # Errors
///
/// [`LinkError`] when the service cannot be reached or the connection fails.
fn talk(
    events: &async_channel::Sender<Event>,
    asks: &Receiver<Ask>,
    pending: &AtomicUsize,
) -> Result<(), LinkError> {
    let mut control = open(service_program().as_deref())?;
    let (version, devices) = state(ask(&mut control, &Request::ListDevices)?)?;
    let mut watching = open(None)?;
    let follow = events.clone();
    std::thread::Builder::new()
        .name("aurion-watch".to_owned())
        .spawn(move || {
            if let Err(why) = watch(&mut watching, version, &follow) {
                let failed = Event::Link(Link::Failed(why.to_string()));
                if follow.send_blocking(failed).is_err() {
                    crate::report(&format!("the service link ended: {why}"));
                }
            }
        })
        .map_err(LinkError::Start)?;
    if events.send_blocking(Event::Link(Link::Connected)).is_err()
        || events
            .send_blocking(Event::State(version, devices))
            .is_err()
    {
        return Ok(());
    }
    loop {
        let told = match asks.recv_timeout(KEEPALIVE) {
            Ok(each) => send(&mut control, each, (events, pending))?,
            Err(RecvTimeoutError::Timeout) => {
                hello(&mut control)?;
                !events.is_closed()
            }
            Err(RecvTimeoutError::Disconnected) => false,
        };
        if !told {
            return Ok(());
        }
    }
}

/// Runs the link: says it is connecting, then talks with the service until the window goes,
/// and says why when the link fails.
pub(crate) fn run(
    events: &async_channel::Sender<Event>,
    asks: &Receiver<Ask>,
    pending: &Arc<AtomicUsize>,
) {
    if events.send_blocking(Event::Link(Link::Connecting)).is_err() {
        return;
    }
    if let Err(why) = talk(events, asks, pending) {
        let failed = Event::Link(Link::Failed(why.to_string()));
        if events.send_blocking(failed).is_err() {
            crate::report(&format!("the service link ended: {why}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use aurion_proto::wire::VERSION;

    use super::*;

    /// The service's replies already written, and the window's requests as they come.
    struct Script {
        /// The bytes the window reads.
        replies: io::Cursor<Vec<u8>>,
        /// The bytes the window writes.
        requests: Vec<u8>,
    }

    impl Read for Script {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.replies.read(buf)
        }
    }

    impl Write for Script {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.requests.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Checks that a watch whose window has gone ends after the reply in hand: with replies at
    /// one version scripted, it asks once and returns.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_watch_ends_with_its_window() {
        let mut replies = Vec::new();
        for _ in 0..3 {
            let state = Reply::State {
                version: StateVersion(4),
                devices: DeviceList::default(),
            };
            write_frame(&mut replies, &state.encode(), MAX_REPLY).unwrap();
        }
        let mut script = Script {
            replies: io::Cursor::new(replies),
            requests: Vec::new(),
        };
        let (events, inbox) = async_channel::bounded(1);
        drop(inbox);
        watch(&mut script, StateVersion(4), &events).unwrap();
        let watch = Request::Watch {
            since: StateVersion(4),
        }
        .encode();
        let mut one = u32::try_from(watch.len()).unwrap().to_le_bytes().to_vec();
        one.extend(watch);
        assert_eq!(script.requests, one);
        assert_eq!(script.requests[4], VERSION);
    }
}
