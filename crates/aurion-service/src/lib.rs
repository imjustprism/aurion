//! Aurion's lighting service: a per-user process that owns the devices, renders the effects and
//! serves clients over a pipe only its user can open.
//!
//! [`run`] takes the pipe first, so a second service of the same user touches no device. It
//! starts the engine and serves the pipe before any device, then finds the devices in the
//! drivers' id tables, claims them machine-wide, and gives each its own I/O thread and
//! mailbox. A client's rescan looks again and drives again the devices it lost. A `Stop`
//! request, Ctrl+C or a console close, the session ending (log off, shut down) and a panic
//! each put every device back in its defined state before the process ends.
//!
//! [`family`] holds the per-device start sequences and identities, public so `aurion-probe`
//! proves the very bytes the service sends.

mod device;
mod engine;
#[cfg(windows)]
pub mod family;
/// No devices are found on a platform without backends yet.
#[cfg(not(windows))]
mod family {
    use aurion_proto::DeviceId;

    use crate::fleet::Found;

    /// Finds nothing: this platform has no device backends yet.
    pub(crate) fn discover(_claim: crate::Claim, _start: impl Fn(DeviceId) -> bool) -> Vec<Found> {
        Vec::new()
    }
}
mod fleet;
mod ipc;
mod mailbox;
mod model;
mod shutdown;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use aurion_hal::pipe::{
    DeviceClaim, PipeError, PipeListener, claim_devices, on_console_stop, on_session_end,
};
use aurion_proto::DeviceList;

use crate::fleet::Fleet;
use crate::model::Model;
use crate::shutdown::Shutdown;

/// How long a stop waits for every device to be put back.
const RESTORE_WAIT: Duration = Duration::from_secs(3);
/// How long the console handler and the session window wait for the stop to finish before
/// the system ends the process anyway; past [`RESTORE_WAIT`].
const END_WAIT: Duration = Duration::from_secs(4);

/// Tells the user on stderr what went wrong or what was refused, once per cause; a device's
/// fault and its cause also reach every client through the device list.
#[expect(
    clippy::print_stderr,
    reason = "the service has no log file yet; faults reach clients through the device list"
)]
pub fn report(message: &dyn std::fmt::Display) {
    eprintln!("aurion-service: {message}");
}

/// Why the service could not start; nothing was sent to a device.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// The pipe is taken by another service of this user, or cannot be made.
    #[error("taking the service pipe failed: {0}")]
    Pipe(#[from] PipeError),
    /// A thread of the service could not be started.
    #[error("starting the {name} thread failed: {source}")]
    Thread {
        /// The thread.
        name: &'static str,
        /// Why.
        source: io::Error,
    },
}

/// Who holds the machine-wide claim on the devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Claim {
    /// This service: it may open the devices.
    Held,
    /// Another service, or nobody could take it: no device is opened.
    Elsewhere,
}

/// Whether anything that changes the device was sent before a start failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touched {
    /// Nothing, or only requests that read.
    Nothing,
    /// A write that may have changed the device.
    Written,
}

/// Why a device did not start.
#[derive(Debug, thiserror::Error)]
#[error("{fault}: {cause}")]
pub struct Unstarted {
    /// The fault it is listed with.
    pub fault: aurion_proto::Fault,
    /// What went wrong, in the system's or the device's words.
    pub cause: String,
    /// Whether the device must be put back.
    pub touched: Touched,
}

/// What every thread of the service shares.
#[derive(Debug)]
pub(crate) struct Core {
    /// The devices and their lighting.
    pub(crate) model: Model,
    /// Every device thread's mailbox.
    pub(crate) fleet: Arc<Fleet>,
    /// The stop.
    pub(crate) stop: Arc<Shutdown>,
    /// The machine-wide claim on the devices, once taken.
    claim: Mutex<Option<DeviceClaim>>,
    /// Held while a rescan runs, so two never cross.
    rescanning: Mutex<()>,
}

impl Core {
    /// Returns the core of a service holding `list`.
    pub(crate) fn new(list: DeviceList) -> Arc<Self> {
        let fleet = Arc::new(Fleet::default());
        Arc::new(Self {
            model: Model::new(list),
            stop: Arc::new(Shutdown::new(Arc::clone(&fleet))),
            fleet,
            claim: Mutex::new(None),
            rescanning: Mutex::new(()),
        })
    }

    /// Takes the machine-wide claim unless held already; returns who holds it.
    fn claim(&self) -> Claim {
        let mut claim = self.claim.lock().unwrap_or_else(PoisonError::into_inner);
        if claim.is_none() {
            match claim_devices() {
                Ok(taken) => *claim = Some(taken),
                Err(why) => report(&why),
            }
        }
        if claim.is_some() {
            Claim::Held
        } else {
            Claim::Elsewhere
        }
    }

    /// Looks for devices: adds new ones and drives again the ones that are not driven, then
    /// starts their threads; returns the version after. Once the service stops, a rescan does
    /// nothing, and the stop waits for one that runs, so every started device is put back.
    pub(crate) fn rescan(self: &Arc<Self>) -> aurion_proto::StateVersion {
        let _one = self
            .rescanning
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.model.stopping() {
            return self.model.snapshot().0;
        }
        let found = family::discover(self.claim(), |id| fleet::needs_start(self, id));
        fleet::start(self, found);
        self.model.snapshot().0
    }
}

/// Starts a named thread running `work`.
///
/// # Errors
///
/// [`StartError::Thread`] when the system cannot start it.
fn spawn(name: &'static str, work: impl FnOnce() + Send + 'static) -> Result<(), StartError> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .map(drop)
        .map_err(|source| StartError::Thread { name, source })
}

/// Returns the function the console handler and the session window run: ask the stop, then
/// wait for it within [`END_WAIT`].
fn ending(core: &Arc<Core>) -> Box<dyn Fn() + Send + Sync> {
    let stop = Arc::clone(&core.stop);
    Box::new(move || {
        stop.ask();
        if !stop.wait_done(END_WAIT) {
            report(&"the system ends the service before every device was put back");
        }
    })
}

/// Runs the service until it is asked to stop, then puts every device back.
///
/// # Errors
///
/// [`StartError`] when the pipe is taken or cannot be made, or a thread cannot start; no
/// device was opened then.
pub fn run() -> Result<(), StartError> {
    let listener = PipeListener::bind(ipc::CLIENTS)?;
    let core = Core::new(DeviceList::default());
    shutdown::on_panic(Arc::clone(&core.stop));
    if let Err(why) = on_console_stop(ending(&core)) {
        report(&format!("Ctrl+C will not put devices back: {why}"));
    }
    let session = on_session_end(ending(&core));
    if let Err(why) = &session {
        report(&format!(
            "log off and shut down will not put devices back: {why}"
        ));
    }
    let engine = Arc::clone(&core);
    spawn("aurion-engine", move || {
        engine::run(&engine.model, &engine.fleet);
    })?;
    let pipe = Arc::clone(&core);
    spawn("aurion-pipe", move || ipc::serve(listener, &pipe))?;
    core.rescan();
    core.stop.wait_asked();
    core.model.stop();
    let no_rescan = core
        .rescanning
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let left = core.stop.stop_devices(RESTORE_WAIT);
    if left > 0 {
        report(&format!("{left} devices were not put back"));
    }
    core.stop.finish();
    drop(no_rescan);
    drop(session);
    Ok(())
}

#[cfg(test)]
mod tests;
