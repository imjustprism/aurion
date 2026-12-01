//! The app's link to the lighting service: the devices and their state come from the service,
//! and every change goes to it as a [`Command`]; the app never touches a device.
//!
//! A command is applied to the window's own copy at once, so the controls answer without a
//! round trip, and sent to the service on a link thread. A watch thread on a second connection
//! follows the service's state; a state that arrives while commands are still on their way is
//! held, and shown once the service has answered them all, so a slider never jumps back. When
//! the service is not running, the link starts `aurion-service` from beside the app and says
//! what it is doing, or why it failed.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::Duration;

use aurion_hal::pacing::{Stopwatch, settle};
use aurion_hal::pipe::{PipeError, PipeStream, spawn_hidden};
use aurion_proto::wire::{Deadline, MAX_REPLY, MAX_REQUEST, WireError, read_frame, write_frame};
use aurion_proto::{
    Command, CommandError, Device, DeviceList, Refusal, Reply, Request, StateVersion,
};
use gpui_kit::{Context, Task, Window};

use crate::app::Lights;
use crate::workspace::Row;
use crate::{report, sample};

/// Commands that may wait for the link thread before the window refuses more.
const QUEUE: usize = 64;
/// How long the link keeps trying to reach a service it started.
const CONNECT_WAIT: Duration = Duration::from_secs(10);
/// How long it waits between tries.
const RETRY: Duration = Duration::from_millis(250);
/// How long a connect waits for a busy pipe.
const BUSY_WAIT: Duration = Duration::from_secs(1);
/// How long one read or write on the pipe waits.
const STREAM_WAIT: Duration = Duration::from_secs(1);
/// How long a reply may take; past the service's longest watch.
const REPLY_WAIT: Duration = Duration::from_secs(10);
/// How long a reply may take to arrive whole once its first byte has come.
const FRAME_WAIT: Duration = Duration::from_secs(5);
/// How long the link thread waits for a command before it looks again on its own.
const IDLE_WAKE: Duration = Duration::from_secs(60);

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

/// Returns where the devices come from as Settings > About says it.
pub(crate) const fn source(link: &Link) -> &'static str {
    match link {
        Link::Samples => "Samples",
        Link::Connecting => "The lighting service, connecting",
        Link::Connected => "The lighting service",
        Link::Failed(_) => "The lighting service, not reachable",
    }
}

/// Why the link to the service ended.
#[derive(Debug, thiserror::Error)]
enum LinkError {
    /// The service could not be started.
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
enum Event {
    /// The service's state at a version.
    State(StateVersion, DeviceList),
    /// The service has answered every command sent.
    Settled,
    /// The service refused a command the window had applied.
    Refused(CommandError),
    /// How the link is going.
    Link(Link),
}

/// The window's end of the link.
#[derive(Debug)]
pub(crate) struct Service {
    /// How the link is going.
    link: Link,
    /// Where commands go, while linked.
    commands: Option<SyncSender<Command>>,
    /// The commands sent and not yet answered.
    pending: Arc<AtomicUsize>,
    /// The newest state not shown yet.
    latest: Option<(StateVersion, DeviceList)>,
    /// The version shown, once one is.
    shown: Option<StateVersion>,
    /// The task that hands the link's events to the window.
    _events: Option<Task<()>>,
}

impl Service {
    /// Returns the end of a window that shows the sample devices.
    pub(crate) fn samples() -> Self {
        Self {
            link: Link::Samples,
            commands: None,
            pending: Arc::default(),
            latest: None,
            shown: None,
            _events: None,
        }
    }

    /// Returns how the link is going.
    pub(crate) const fn link(&self) -> &Link {
        &self.link
    }

    /// Sends `command`, already applied to the window's copy, to the service.
    pub(crate) fn send(&self, command: &Command) {
        let Some(commands) = &self.commands else {
            return;
        };
        self.pending.fetch_add(1, Ordering::AcqRel);
        if commands.try_send(command.clone()).is_err() {
            self.pending.fetch_sub(1, Ordering::AcqRel);
            report(
                &"a change was not sent to the service; the next state from it shows what it holds",
            );
        }
    }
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
fn ask(stream: &mut PipeStream, request: &Request) -> Result<Reply, LinkError> {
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
                return match ask(&mut stream, &Request::Hello)? {
                    Reply::Welcome => Ok(stream),
                    Reply::Refusal(refusal) => Err(LinkError::Refused(refusal)),
                    Reply::State { .. }
                    | Reply::Applied { .. }
                    | Reply::Refused(_)
                    | Reply::Stopping => Err(LinkError::OutOfTurn),
                };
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

/// Returns the state a reply carries.
///
/// # Errors
///
/// [`LinkError::Refused`] or [`LinkError::OutOfTurn`] for any other reply.
fn state(reply: Reply) -> Result<(StateVersion, DeviceList), LinkError> {
    match reply {
        Reply::State { version, devices } => Ok((version, devices)),
        Reply::Refusal(refusal) => Err(LinkError::Refused(refusal)),
        Reply::Welcome | Reply::Applied { .. } | Reply::Refused(_) | Reply::Stopping => {
            Err(LinkError::OutOfTurn)
        }
    }
}

/// Follows the service's state on `stream` from `since`, telling `events` of each new one,
/// until the window or the connection goes.
///
/// # Errors
///
/// [`LinkError`] when the connection fails.
fn watch(
    mut stream: PipeStream,
    mut since: StateVersion,
    events: &async_channel::Sender<Event>,
) -> Result<(), LinkError> {
    loop {
        let (version, devices) = state(ask(&mut stream, &Request::Watch { since })?)?;
        if version != since {
            since = version;
            if events
                .send_blocking(Event::State(version, devices))
                .is_err()
            {
                return Ok(());
            }
        }
    }
}

/// Reaches the service, sends its state and starts the watch, then sends each command until
/// the window drops its end.
///
/// # Errors
///
/// [`LinkError`] when the service cannot be reached or the connection fails.
fn talk(
    events: &async_channel::Sender<Event>,
    commands: &Receiver<Command>,
    pending: &AtomicUsize,
) -> Result<(), LinkError> {
    let mut control = open(service_program().as_deref())?;
    let (version, devices) = state(ask(&mut control, &Request::ListDevices)?)?;
    let watching = open(None)?;
    let follow = events.clone();
    std::thread::Builder::new()
        .name("aurion-watch".to_owned())
        .spawn(move || {
            if let Err(why) = watch(watching, version, &follow) {
                let failed = Event::Link(Link::Failed(why.to_string()));
                if follow.send_blocking(failed).is_err() {
                    report(&format!("the service link ended: {why}"));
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
        let command = match commands.recv_timeout(IDLE_WAKE) {
            Ok(command) => command,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        let told = match ask(&mut control, &Request::Apply(command))? {
            Reply::Applied { .. } => true,
            Reply::Refused(error) => events.send_blocking(Event::Refused(error)).is_ok(),
            Reply::Refusal(refusal) => return Err(LinkError::Refused(refusal)),
            Reply::Welcome | Reply::State { .. } | Reply::Stopping => {
                return Err(LinkError::OutOfTurn);
            }
        };
        let settled = pending.fetch_sub(1, Ordering::AcqRel) == 1;
        if !told || (settled && events.send_blocking(Event::Settled).is_err()) {
            return Ok(());
        }
    }
}

impl Lights {
    /// Links the window to the service: starts the link thread and hands its events to the
    /// window as they come.
    pub(crate) fn link_service(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        let (events, inbox) = async_channel::bounded(QUEUE);
        let (commands, outbox) = mpsc::sync_channel(QUEUE);
        let pending = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&pending);
        let started = std::thread::Builder::new()
            .name("aurion-link".to_owned())
            .spawn(move || {
                if events.send_blocking(Event::Link(Link::Connecting)).is_err() {
                    return;
                }
                if let Err(why) = talk(&events, &outbox, &counted) {
                    let failed = Event::Link(Link::Failed(why.to_string()));
                    if events.send_blocking(failed).is_err() {
                        report(&format!("the service link ended: {why}"));
                    }
                }
            });
        let task = cx.spawn_in(window, async move |this, app| {
            while let Ok(event) = inbox.recv().await {
                let taken = this.update_in(app, |lights, shown, view| {
                    lights.on_service(event, shown, view);
                });
                if taken.is_err() {
                    break;
                }
            }
        });
        self.service = Service {
            link: match started {
                Ok(_) => Link::Connecting,
                Err(why) => Link::Failed(LinkError::Start(why).to_string()),
            },
            commands: Some(commands),
            pending,
            latest: None,
            shown: None,
            _events: Some(task),
        };
        cx.notify();
    }

    /// Takes one event of the link.
    fn on_service(&mut self, event: Event, window: &mut Window, cx: &mut Context<'_, Self>) {
        match event {
            Event::State(version, devices) => {
                self.service.latest = Some((version, devices));
                self.show_latest(window, cx);
            }
            Event::Settled => self.show_latest(window, cx),
            Event::Refused(error) => self.refusal = Some(error),
            Event::Link(link) => self.on_link(link, window, cx),
        }
        cx.notify();
    }

    /// Takes how the link is going; a link that failed drops the devices it showed, whose
    /// state is no longer known, so the stage says why and offers to look again.
    fn on_link(&mut self, link: Link, window: &mut Window, cx: &mut Context<'_, Self>) {
        let failed = match link {
            Link::Failed(_) => true,
            Link::Samples | Link::Connecting | Link::Connected => false,
        };
        self.service.link = link;
        if failed {
            self.service.commands = None;
            self.service.latest = None;
            self.model
                .update(cx, |model, _| *model = DeviceList::default());
            self.select(Row::All, window, cx);
        }
    }

    /// Shows the newest state from the service once no command is on its way, keeping the
    /// selection when its device is still there.
    fn show_latest(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.service.pending.load(Ordering::Acquire) > 0 {
            return;
        }
        let Some((version, devices)) = self.service.latest.take() else {
            return;
        };
        if self.service.shown.is_some_and(|shown| version < shown) {
            return;
        }
        let first = self.service.shown.is_none();
        self.service.shown = Some(version);
        let gone = match self.row {
            Row::Device(id) | Row::Zone(id, _) => devices.get(id).is_none(),
            Row::All => false,
        };
        if first {
            self.expanded = several_zones(&devices);
        }
        self.model.update(cx, |model, _| *model = devices);
        if gone {
            self.select(Row::All, window, cx);
        }
        self.sync_controls(window, cx);
    }

    /// Looks for the devices again: the samples afresh, or the service's state from a new link.
    pub(crate) fn look_again(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.service.link != Link::Samples {
            self.link_service(window, cx);
            return;
        }
        let Ok(list) = sample::devices() else {
            return;
        };
        self.expanded = several_zones(&list);
        self.model.update(cx, |model, _| *model = list);
        self.select(Row::All, window, cx);
    }
}

/// Returns the devices of `list` that start expanded in the tree: those with several zones.
pub(crate) fn several_zones(
    list: &DeviceList,
) -> std::collections::HashSet<aurion_proto::DeviceId> {
    list.devices()
        .iter()
        .filter(|device| device.zones().len() > 1)
        .map(Device::id)
        .collect()
}
