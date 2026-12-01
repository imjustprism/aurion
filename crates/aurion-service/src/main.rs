//! Aurion's lighting service: a per-user process that owns the devices, renders the effects and
//! serves clients over a pipe only its user can open.
//!
//! It takes the pipe first, so a second service touches no device. Then it finds the devices
//! in the drivers' id tables, gives each its own I/O thread and mailbox, and waits a bounded
//! time for each to start. The engine thread renders from the state and the pipe thread serves
//! clients. On Ctrl+C, a console close, log off or shut down, and on a panic, every device is
//! put back in its defined state before the process ends.

mod device;
mod engine;
#[cfg(windows)]
mod found;
mod ipc;
mod mailbox;
mod model;
mod shutdown;

use std::collections::HashSet;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use anyhow::Context as _;
use aurion_core::Hz;
use aurion_drivers::{
    gigabyte_it57xx as fusion, lianli_ene6k77 as lianli, sapphire_nitro_glow_v3 as nitro,
};
use aurion_hal::pacing::Stopwatch;
use aurion_hal::pipe::{PipeListener, on_console_stop};
use aurion_proto::{DeviceId, DeviceList, Fault};

use crate::device::{Candidate, Seat};
use crate::engine::Output;
use crate::mailbox::Mailbox;
use crate::model::Model;
use crate::shutdown::Shutdown;

/// How long the devices together may take to start before the late ones are marked as not
/// answering.
const START_WAIT: Duration = Duration::from_secs(10);
/// How long a stop waits for every device to be put back.
const RESTORE_WAIT: Duration = Duration::from_secs(3);
/// How long the console handler waits for the stop to finish before the system ends the
/// process anyway; past [`RESTORE_WAIT`].
const CONSOLE_WAIT: Duration = Duration::from_secs(4);

/// Tells the user on stderr what went wrong or what was refused, once per cause.
#[expect(
    clippy::print_stderr,
    reason = "the service has no log yet, and stderr is the one place that says why"
)]
pub(crate) fn report(message: &dyn std::fmt::Display) {
    eprintln!("aurion-service: {message}");
}

/// Returns the devices the service drives.
fn discover() -> Vec<Candidate> {
    #[cfg(windows)]
    let found = found::discover();
    #[cfg(not(windows))]
    let found = Vec::new();
    found
}

/// Returns the rate the engine renders moving effects at: the fastest any driver takes.
fn engine_rate() -> Hz {
    [
        lianli::MAX_FRAME_RATE,
        fusion::MAX_FRAME_RATE,
        nitro::MAX_FRAME_RATE,
    ]
    .into_iter()
    .max()
    .unwrap_or(Hz::clamped(1))
}

/// Starts each candidate's thread and waits up to [`START_WAIT`] in all for each to start or
/// fail; marks the late ones as not answering and returns the outputs the engine sends to.
///
/// # Errors
///
/// When a thread cannot be started.
fn start_devices(
    candidates: Vec<Candidate>,
    model: &Arc<Model>,
    mailboxes: &[Arc<Mailbox>],
) -> anyhow::Result<Vec<Output>> {
    let (started, answers) = mpsc::channel();
    let mut outputs = Vec::with_capacity(candidates.len());
    for (candidate, mailbox) in candidates.into_iter().zip(mailboxes) {
        let id = candidate.device.id();
        let seat = Seat {
            id,
            name: format!("{} {}", candidate.device.vendor, candidate.device.name),
            model: Arc::clone(model),
            mailbox: Arc::clone(mailbox),
            started: started.clone(),
        };
        let open = candidate.open;
        thread::Builder::new()
            .name(format!("aurion-device-{}", id.get()))
            .spawn(move || open(&seat))
            .context("starting a device thread")?;
        outputs.push(Output {
            id,
            mailbox: Arc::clone(mailbox),
        });
    }
    let mut waiting: HashSet<DeviceId> = outputs.iter().map(|output| output.id).collect();
    let clock = Stopwatch::start();
    while !waiting.is_empty() {
        let Ok(id) = answers.recv_timeout(START_WAIT.saturating_sub(clock.elapsed())) else {
            break;
        };
        waiting.remove(&id);
    }
    for output in outputs.iter().filter(|output| waiting.contains(&output.id)) {
        report(&format!("device {}: {}", output.id.get(), Fault::NoAnswer));
        model.fault(
            output.id,
            Fault::NoAnswer,
            "no answer within the start wait".to_owned(),
        );
        output.mailbox.stop();
    }
    Ok(outputs)
}

/// Starts a named thread running `work`.
///
/// # Errors
///
/// When the system cannot start it.
fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> anyhow::Result<()> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .map(drop)
        .with_context(|| format!("starting the {name} thread"))
}

/// Runs the service until it is asked to stop, then puts every device back.
///
/// # Errors
///
/// When the pipe is taken by another service or cannot be made, or a thread cannot start.
fn run() -> anyhow::Result<()> {
    let listener = PipeListener::bind(u32::try_from(ipc::MAX_CLIENTS).unwrap_or(4))
        .context("taking the service pipe")?;
    let candidates = discover();
    let devices: Vec<_> = candidates.iter().map(|each| each.device.clone()).collect();
    let model = Arc::new(Model::new(
        DeviceList::new(devices).context("listing the devices found")?,
    ));
    let mailboxes: Vec<Arc<Mailbox>> = candidates
        .iter()
        .map(|_| Arc::new(Mailbox::default()))
        .collect();
    let stop = Arc::new(Shutdown::new(mailboxes.clone()));
    shutdown::on_panic(Arc::clone(&stop));
    let console = Arc::clone(&stop);
    let handled = on_console_stop(Box::new(move || {
        console.ask();
        if !console.wait_done(CONSOLE_WAIT) {
            report(&"the system ends the service before every device was put back");
        }
    }));
    if let Err(why) = handled {
        report(&format!(
            "Ctrl+C and log off will not put devices back: {why}"
        ));
    }
    let outputs = start_devices(candidates, &model, &mailboxes)?;
    let engine_model = Arc::clone(&model);
    spawn("aurion-engine", move || {
        engine::run(&engine_model, &outputs, engine_rate());
    })?;
    let pipe_model = Arc::clone(&model);
    spawn("aurion-pipe", move || ipc::serve(listener, &pipe_model))?;
    stop.wait_asked();
    model.stop();
    let left = stop.stop_devices(RESTORE_WAIT);
    if left > 0 {
        report(&format!("{left} devices were not put back in time"));
    }
    stop.finish();
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&format!("{error:#}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
