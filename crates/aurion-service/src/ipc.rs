//! The service's side of the pipe: one thread per client, one request and one reply at a time.
//!
//! A client says hello first; then it may list the devices, apply a [`aurion_proto::Command`] and watch the
//! state. Every change goes through the model, the one mutation path. A request that does not
//! decode ends the conversation after a refusal.

use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use aurion_hal::pacing::Stopwatch;
use aurion_hal::pipe::{PipeError, PipeListener, PipeStream};
use aurion_proto::wire::{Deadline, MAX_REPLY, MAX_REQUEST, WireError, read_frame, write_frame};
use aurion_proto::{Refusal, Reply, Request};

use crate::model::Model;
use crate::report;

/// The most clients served at once.
pub(crate) const MAX_CLIENTS: usize = 4;
/// How long the accept loop waits for a client before it looks at the stop again.
const ACCEPT_WAIT: Duration = Duration::from_millis(250);
/// How long one read or write on a client's pipe may wait.
const STREAM_WAIT: Duration = Duration::from_millis(500);
/// How long a watch waits for a change before it answers with the state as it is.
pub(crate) const WATCH_WAIT: Duration = Duration::from_secs(5);
/// How long a request may take to arrive whole once its first byte has come.
const FRAME_WAIT: Duration = Duration::from_secs(2);
/// Accept failures in a row after which the service stops serving clients.
const ACCEPT_FAILURES: usize = 3;

/// Returns the reply to `request`, `greeted` saying whether the client said hello yet.
pub(crate) fn answer(request: Request, greeted: &mut bool, model: &Model) -> Reply {
    match request {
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
        Request::Rescan | Request::Stop => Reply::Refusal(Refusal::Malformed),
        Request::ListDevices => {
            let (version, devices) = model.snapshot();
            Reply::State { version, devices }
        }
        Request::Apply(command) => match model.apply(&command) {
            Ok(version) => Reply::Applied { version },
            Err(error) => Reply::Refused(error),
        },
        Request::Watch { since } => {
            let seen = model.watch(since, WATCH_WAIT);
            let (version, devices) = seen
                .list
                .map_or_else(|| model.snapshot(), |devices| (seen.version, devices));
            Reply::State { version, devices }
        }
    }
}

/// Talks with one client over `stream` until it leaves, fails, sends what does not decode, or
/// the service stops.
pub(crate) fn converse<S: Read + Write>(stream: &mut S, model: &Model) {
    let mut greeted = false;
    let clock = Stopwatch::start();
    let elapsed = || clock.elapsed();
    let deadline = Deadline {
        within: FRAME_WAIT,
        clock: &elapsed,
    };
    loop {
        let frame = match read_frame(stream, MAX_REQUEST, deadline) {
            Ok(frame) => frame,
            Err(WireError::Idle) if !model.stopping() => continue,
            Err(_) => return,
        };
        let (reply, end) = match Request::decode(&frame) {
            Ok(request) => (answer(request, &mut greeted, model), false),
            Err(_) => (Reply::Refusal(Refusal::Malformed), true),
        };
        if write_frame(stream, &reply.encode(), MAX_REPLY).is_err() || end {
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

/// Serves clients on `listener` until the model stops, at most [`MAX_CLIENTS`] at once; a
/// client past that is told the service is busy.
pub(crate) fn serve(mut listener: PipeListener, model: &Arc<Model>) {
    let clients = Arc::new(AtomicUsize::new(0));
    let mut failures = 0;
    while !model.stopping() {
        let mut stream = match listener.accept(ACCEPT_WAIT) {
            Ok(None) => continue,
            Ok(Some(stream)) => stream,
            Err(error) => {
                failures += 1;
                report(&format!("waiting for a client failed: {error}"));
                if failures >= ACCEPT_FAILURES || matches!(error, PipeError::Abandoned) {
                    report(&"the service stops taking clients; devices keep running");
                    return;
                }
                continue;
            }
        };
        failures = 0;
        stream.set_wait(STREAM_WAIT);
        if clients.fetch_add(1, Ordering::AcqRel) >= MAX_CLIENTS {
            clients.fetch_sub(1, Ordering::AcqRel);
            let busy = Reply::Refusal(Refusal::Busy).encode();
            if let Err(error) = write_frame(&mut stream, &busy, MAX_REPLY) {
                report(&format!(
                    "telling a client the service is busy failed: {error}"
                ));
            }
            continue;
        }
        spawn_client(stream, Counted(Arc::clone(&clients)), Arc::clone(model));
    }
}

/// Starts the thread that talks with one client.
fn spawn_client(mut stream: PipeStream, counted: Counted, model: Arc<Model>) {
    let started = std::thread::Builder::new()
        .name("aurion-client".to_owned())
        .spawn(move || {
            let _held = counted;
            converse(&mut stream, &model);
        });
    if let Err(error) = started {
        report(&format!("starting a client thread failed: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use aurion_core::EffectKind;
    use aurion_proto::wire::Deadline;
    use aurion_proto::{Command, CommandError, DeviceId, StateVersion, Target};

    use super::*;
    use crate::model::tests::one_light;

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

    /// Returns the replies the service gives to `frames`, sent in order.
    ///
    /// # Panics
    ///
    /// When a reply does not decode.
    fn talk(model: &Model, frames: &[Vec<u8>]) -> Vec<Reply> {
        let mut input = Vec::new();
        for frame in frames {
            write_frame(&mut input, frame, MAX_REQUEST).unwrap();
        }
        let mut script = Script {
            input: io::Cursor::new(input),
            output: Vec::new(),
        };
        converse(&mut script, model);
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
        let model = one_light();
        let breathe = Command::SetEffect {
            target: Target::AllDevices,
            effect: EffectKind::Breathing,
        };
        let missing = Command::ApplyToAll {
            from: DeviceId::new(9),
        };
        let replies = talk(
            &model,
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

    /// Checks that a request that does not decode gets a refusal and ends the conversation.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_bad_request_ends_the_conversation() {
        let model = one_light();
        let replies = talk(&model, &[vec![1, 77, 0xA5], Request::Hello.encode()]);
        assert_eq!(replies, [Reply::Refusal(Refusal::Malformed)]);
    }
}
