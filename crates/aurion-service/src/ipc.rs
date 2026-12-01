//! The service's side of the pipe: one thread per client, one request and one reply at a time.
//!
//! A client says hello first; then it may list the devices, apply a [`aurion_proto::Command`],
//! watch the state, ask for a rescan or ask the service to stop. Every change goes through the
//! model, the one mutation path. A request that does not decode ends the conversation after a
//! refusal; a client quiet for [`CLIENT_IDLE`] is let go, and a request that stalls mid-frame
//! is cut off.

use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use aurion_hal::pacing::{Stopwatch, settle};
use aurion_hal::pipe::{PipeError, PipeListener, PipeStream};
use aurion_proto::wire::{Deadline, MAX_REPLY, MAX_REQUEST, WireError, read_frame, write_frame};
use aurion_proto::{DeviceList, Refusal, Reply, Request, StateVersion, state_frame};

use crate::{Core, report};

/// The most clients served at once.
pub(crate) const CLIENTS: u32 = 4;
/// How long the accept loop waits for a client before it looks at the stop again.
const ACCEPT_WAIT: Duration = Duration::from_secs(1);
/// How long one read or write on a client's pipe may wait.
const STREAM_WAIT: Duration = Duration::from_secs(1);
/// How long a request may take to arrive whole once its first byte has come.
const FRAME_WAIT: Duration = Duration::from_secs(2);
/// How long a client may say nothing before it is let go; its link sends a hello at least
/// this often.
pub(crate) const CLIENT_IDLE: Duration = Duration::from_secs(60);
/// How long a watch waits for a change before it answers with the state as it is.
pub(crate) const WATCH_WAIT: Duration = Duration::from_secs(15);
/// How long the pipe is held after serving ends, for the devices to be put back.
const HOLD_WAIT: Duration = Duration::from_secs(5);

/// The answer to one request: a reply, or the shared state, written without a copy.
#[derive(Debug)]
pub(crate) enum Answer {
    /// A reply.
    Reply(Reply),
    /// The state at a version.
    State(StateVersion, Arc<DeviceList>),
}

impl Answer {
    /// Returns the answer's frame.
    fn encode(&self) -> Vec<u8> {
        match self {
            Self::Reply(reply) => reply.encode(),
            Self::State(version, devices) => state_frame(*version, devices),
        }
    }
}

/// Returns the answer to `request`, `greeted` saying whether the client said hello yet.
pub(crate) fn answer(request: Request, greeted: &mut bool, core: &Arc<Core>) -> Answer {
    let reply = match request {
        Request::Hello => {
            *greeted = true;
            Reply::Welcome
        }
        Request::ListDevices
        | Request::Apply(_)
        | Request::Watch { .. }
        | Request::Rescan
        | Request::Stop
            if !*greeted =>
        {
            Reply::Refusal(Refusal::HelloFirst)
        }
        Request::ListDevices => {
            let (version, devices) = core.model.snapshot();
            return Answer::State(version, devices);
        }
        Request::Apply(command) => match core.model.apply(&command) {
            Ok(version) => Reply::Applied { version },
            Err(error) => Reply::Refused(error),
        },
        Request::Watch { since } => {
            let seen = core.model.watch(since, WATCH_WAIT);
            let (version, devices) = seen
                .list
                .map_or_else(|| core.model.snapshot(), |devices| (seen.version, devices));
            return Answer::State(version, devices);
        }
        Request::Rescan => Reply::Applied {
            version: core.rescan(),
        },
        Request::Stop => {
            core.stop.ask();
            Reply::Stopping
        }
    };
    Answer::Reply(reply)
}

/// Talks with one client over `stream` until it leaves, fails, sends what does not decode,
/// stays quiet past [`CLIENT_IDLE`], or the service stops.
pub(crate) fn converse<S: Read + Write>(stream: &mut S, core: &Arc<Core>) {
    let mut greeted = false;
    let clock = Stopwatch::start();
    let elapsed = || clock.elapsed();
    let deadline = Deadline {
        within: FRAME_WAIT,
        clock: &elapsed,
    };
    let mut heard = clock.elapsed();
    loop {
        let frame = match read_frame(stream, MAX_REQUEST, deadline) {
            Ok(frame) => frame,
            Err(WireError::Idle)
                if !core.model.stopping()
                    && clock.elapsed().saturating_sub(heard) < CLIENT_IDLE =>
            {
                continue;
            }
            Err(_) => return,
        };
        heard = clock.elapsed();
        let (answer, end) = match Request::decode(&frame) {
            Ok(request) => (answer(request, &mut greeted, core), false),
            Err(_) => (Answer::Reply(Reply::Refusal(Refusal::Malformed)), true),
        };
        if write_frame(stream, &answer.encode(), MAX_REPLY).is_err() || end {
            return;
        }
    }
}

/// Counts one client while it is held.
struct Counted(Arc<AtomicUsize>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Serves clients on `listener` until the service stops, at most [`CLIENTS`] at once; a client
/// past that is told the service is busy.
///
/// A failed wait for a client is reported and serving goes on, a second after. When serving
/// cannot go on (the pipe was given up, or no new instance can be made), the whole service is
/// asked to stop, since no client could reach it. The pipe is held until the devices are put
/// back, so no second service starts meanwhile.
pub(crate) fn serve(mut listener: PipeListener, core: &Arc<Core>) {
    let clients = Arc::new(AtomicUsize::new(0));
    while !core.model.stopping() {
        let mut stream = match listener.accept(ACCEPT_WAIT) {
            Ok(None) => continue,
            Ok(Some(stream)) => stream,
            Err(error @ (PipeError::Abandoned | PipeError::Create(_))) => {
                report(&format!(
                    "the service cannot take clients any more: {error}"
                ));
                core.stop.ask();
                break;
            }
            Err(error) => {
                report(&format!("waiting for a client failed: {error}"));
                settle(ACCEPT_WAIT);
                continue;
            }
        };
        stream.set_wait(STREAM_WAIT);
        let limit = usize::try_from(CLIENTS).unwrap_or(usize::MAX);
        if clients.fetch_add(1, Ordering::AcqRel) >= limit {
            clients.fetch_sub(1, Ordering::AcqRel);
            let busy = Reply::Refusal(Refusal::Busy).encode();
            if let Err(error) = write_frame(&mut stream, &busy, MAX_REPLY) {
                report(&format!(
                    "telling a client the service is busy failed: {error}"
                ));
            }
            continue;
        }
        spawn_client(stream, Counted(Arc::clone(&clients)), Arc::clone(core));
    }
    if !core.stop.wait_done(HOLD_WAIT) {
        report(&"the pipe was let go before every device was put back");
    }
    drop(listener);
}

/// Starts the thread that talks with one client.
fn spawn_client(mut stream: PipeStream, counted: Counted, core: Arc<Core>) {
    let started = std::thread::Builder::new()
        .name("aurion-client".to_owned())
        .spawn(move || {
            let _held = counted;
            converse(&mut stream, &core);
        });
    if let Err(error) = started {
        report(&format!("starting a client thread failed: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use aurion_core::EffectKind;
    use aurion_proto::{Command, CommandError, DeviceId, Target};

    use super::*;
    use crate::model::tests::light;

    /// A client's requests already written, and the service's replies as they come.
    struct Script {
        /// The bytes the service reads.
        input: io::Cursor<Vec<u8>>,
        /// The bytes the service writes.
        output: Vec<u8>,
    }

    impl Read for Script {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.input.read(buf)
        }
    }

    impl Write for Script {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Returns the core of a service with one light, id 1.
    ///
    /// # Panics
    ///
    /// Never: one device has no duplicate id.
    fn one_light() -> Arc<Core> {
        Core::new(DeviceList::new(vec![light(1)]).unwrap())
    }

    /// Returns the replies the service gives to `frames`, sent in order.
    ///
    /// # Panics
    ///
    /// When a reply does not decode.
    fn talk(core: &Arc<Core>, frames: &[Vec<u8>]) -> Vec<Reply> {
        let mut input = Vec::new();
        for frame in frames {
            write_frame(&mut input, frame, MAX_REQUEST).unwrap();
        }
        let mut script = Script {
            input: io::Cursor::new(input),
            output: Vec::new(),
        };
        converse(&mut script, core);
        let mut replies = Vec::new();
        let mut output = script.output.as_slice();
        let still = || Duration::ZERO;
        let deadline = Deadline {
            within: Duration::from_secs(1),
            clock: &still,
        };
        while let Ok(frame) = read_frame(&mut output, MAX_REPLY, deadline) {
            replies.push(Reply::decode(&frame).unwrap());
        }
        replies
    }

    /// Checks a conversation: nothing before hello, then a list, a command applied and one
    /// refused, a watch past the change.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_client_lists_applies_and_watches() {
        let core = one_light();
        let breathe = Command::SetEffect {
            target: Target::AllDevices,
            effect: EffectKind::Breathing,
        };
        let missing = Command::ApplyToAll {
            from: DeviceId::new(9),
        };
        let replies = talk(
            &core,
            &[
                Request::ListDevices.encode(),
                Request::Hello.encode(),
                Request::Apply(breathe).encode(),
                Request::Apply(missing).encode(),
                Request::Watch {
                    since: StateVersion(0),
                }
                .encode(),
            ],
        );
        assert_eq!(replies.len(), 5);
        assert_eq!(replies[0], Reply::Refusal(Refusal::HelloFirst));
        assert_eq!(replies[1], Reply::Welcome);
        assert_eq!(
            replies[2],
            Reply::Applied {
                version: StateVersion(1)
            }
        );
        assert_eq!(
            replies[3],
            Reply::Refused(CommandError::UnknownDevice(DeviceId::new(9)))
        );
        let Reply::State { version, devices } = &replies[4] else {
            panic!("a watch answers with the state");
        };
        assert_eq!(*version, StateVersion(1));
        let lighting = devices.get(DeviceId::new(1)).unwrap().lighting().unwrap();
        assert_eq!(lighting.effect, EffectKind::Breathing);
    }

    /// Checks that a stop request asks the whole service to stop and says so.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_stop_request_asks_the_shutdown() {
        let core = one_light();
        assert!(!core.stop.asked());
        let replies = talk(&core, &[Request::Hello.encode(), Request::Stop.encode()]);
        assert_eq!(replies, [Reply::Welcome, Reply::Stopping]);
        assert!(core.stop.asked());
    }

    /// Checks that a request that does not decode gets a refusal and ends the conversation.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_bad_request_ends_the_conversation() {
        let core = one_light();
        let replies = talk(&core, &[vec![2, 77, 0xA5], Request::Hello.encode()]);
        assert_eq!(replies, [Reply::Refusal(Refusal::Malformed)]);
    }
}
