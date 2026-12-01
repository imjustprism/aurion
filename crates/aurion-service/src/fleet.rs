//! The device threads the service runs: each device's mailbox, and starting the devices a scan
//! found, each on its own thread, with a watchdog that marks the ones that do not start in time.

use std::collections::BTreeSet;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use aurion_core::Hz;
use aurion_hal::pacing::Stopwatch;
use aurion_proto::{Control, Device, DeviceId, Fault};

use crate::device::Seat;
use crate::mailbox::{Ending, Mailbox};
use crate::{Core, report};

/// How long a device may take to start before it is marked as not answering.
const START_WAIT: Duration = Duration::from_secs(10);

/// Opens, starts and drives one device on its own thread.
pub(crate) type Opener = Box<dyn FnOnce(&Seat) + Send>;

/// A device a scan found, and how its thread starts and drives it.
pub(crate) struct Found {
    /// The device as the service lists it.
    pub(crate) device: Device,
    /// Opens, starts and drives it, or `None` when it is listed with [`Found::fault`] only.
    pub(crate) open: Option<Opener>,
    /// Why it is not driven, when the scan already knows.
    pub(crate) fault: Option<(Fault, String)>,
    /// The most frames a second its driver takes.
    pub(crate) rate: Hz,
}

impl std::fmt::Debug for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Found")
            .field("device", &self.device)
            .field("fault", &self.fault)
            .finish_non_exhaustive()
    }
}

/// One device the engine sends frames to.
#[derive(Clone, Debug)]
pub(crate) struct Output {
    /// The device.
    pub(crate) id: DeviceId,
    /// Its I/O thread's mailbox.
    pub(crate) mailbox: Arc<Mailbox>,
    /// The most frames a second its driver takes.
    pub(crate) rate: Hz,
}

/// Every device thread's mailbox, the newest per device.
#[derive(Debug, Default)]
pub(crate) struct Fleet {
    /// The outputs, one per device.
    outputs: Mutex<Vec<Output>>,
}

impl Fleet {
    /// Returns the outputs locked.
    fn held(&self) -> MutexGuard<'_, Vec<Output>> {
        self.outputs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns a copy of every output.
    pub(crate) fn outputs(&self) -> Vec<Output> {
        self.held().clone()
    }

    /// Returns every mailbox.
    pub(crate) fn mailboxes(&self) -> Vec<Arc<Mailbox>> {
        self.held()
            .iter()
            .map(|output| Arc::clone(&output.mailbox))
            .collect()
    }

    /// Returns the mailbox of device `id`, if it ever had a thread.
    pub(crate) fn mailbox(&self, id: DeviceId) -> Option<Arc<Mailbox>> {
        self.held()
            .iter()
            .find(|output| output.id == id)
            .map(|output| Arc::clone(&output.mailbox))
    }

    /// Records `output`, in place of the device's earlier one.
    pub(crate) fn put(&self, output: Output) {
        let mut outputs = self.held();
        match outputs.iter_mut().find(|each| each.id == output.id) {
            Some(slot) => *slot = output,
            None => outputs.push(output),
        }
    }
}

/// Returns whether a scan should start device `id`: it is new, or faulted with no thread
/// running.
pub(crate) fn needs_start(core: &Core, id: DeviceId) -> bool {
    match core.model.control(id) {
        None => true,
        Some(Control::Faulted { .. }) => {
            core.fleet.mailbox(id).is_none_or(|mailbox| mailbox.ended())
        }
        Some(Control::Driven(_) | Control::Unsupported) => false,
    }
}

/// Lists and starts the devices of `found` that need it; returns at once, a watchdog thread
/// marking the ones that do not start within [`START_WAIT`].
pub(crate) fn start(core: &Arc<Core>, found: Vec<Found>) {
    let (started, answers) = mpsc::channel();
    let mut waiting = BTreeSet::new();
    for each in found {
        let id = each.device.id();
        if !needs_start(core, id) {
            continue;
        }
        let name = format!("{} {}", each.device.vendor, each.device.name);
        let Some(open) = each.open else {
            if let Err(why) = core.model.put(each.device) {
                report(&format!("{name}: not listed: {why}"));
            }
            if let Some((fault, cause)) = each.fault {
                report(&format!("{name}: {fault}: {cause}"));
                core.model.fault(id, fault, cause);
            }
            continue;
        };
        let mailbox = Arc::new(Mailbox::default());
        core.fleet.put(Output {
            id,
            mailbox: Arc::clone(&mailbox),
            rate: each.rate,
        });
        if let Err(why) = core.model.put(each.device) {
            report(&format!("{name}: not listed: {why}"));
            mailbox.end(Ending::Untouched);
            continue;
        }
        let seat = Seat {
            id,
            name,
            core: Arc::clone(core),
            mailbox: Arc::clone(&mailbox),
            started: started.clone(),
        };
        let spawned = thread::Builder::new()
            .name(format!("aurion-device-{}", id.get()))
            .spawn(move || open(&seat));
        match spawned {
            Ok(_) => {
                waiting.insert(id);
            }
            Err(why) => {
                core.model
                    .fault(id, Fault::NotOpened, format!("no thread: {why}"));
                mailbox.end(Ending::Untouched);
            }
        }
    }
    if waiting.is_empty() {
        return;
    }
    let watched = Arc::clone(core);
    let watchdog = thread::Builder::new()
        .name("aurion-start".to_owned())
        .spawn(move || watch_starts(&watched, &answers, waiting));
    if let Err(why) = watchdog {
        report(&format!("no watch on device starts: {why}"));
    }
}

/// Waits up to [`START_WAIT`] for each device of `waiting` to start or fail; marks the late
/// ones as not answering and tells their threads to stop.
fn watch_starts(core: &Core, answers: &mpsc::Receiver<DeviceId>, mut waiting: BTreeSet<DeviceId>) {
    let clock = Stopwatch::start();
    while !waiting.is_empty() {
        let Ok(id) = answers.recv_timeout(START_WAIT.saturating_sub(clock.elapsed())) else {
            break;
        };
        waiting.remove(&id);
    }
    for id in waiting {
        core.model.fault(
            id,
            Fault::NoAnswer,
            format!("no answer within {} s of starting", START_WAIT.as_secs()),
        );
        if let Some(mailbox) = core.fleet.mailbox(id) {
            mailbox.stop();
        }
    }
}
