//! The service's state: every device and the lighting it is asked to show, changed only by a
//! [`Command`] (or a device's fault), versioned so clients and the engine see each change.
//!
//! The lock is held only to apply a change or copy the state out: never across I/O, a render or
//! a log line.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aurion_proto::{Command, CommandError, DeviceId, DeviceList, Fault, StateVersion};

/// The state behind the lock.
#[derive(Debug)]
struct State {
    /// Every device.
    list: DeviceList,
    /// The changes taken since the start.
    version: StateVersion,
    /// Whether the service is stopping.
    stopping: bool,
}

/// The shared state and the bell rung when it changes.
#[derive(Debug)]
pub(crate) struct Model {
    /// The state.
    state: Mutex<State>,
    /// Rung on every change and on stop.
    changed: Condvar,
}

/// What a waiter sees: the version, a copy of the devices when they changed, and whether the
/// service is stopping.
#[derive(Debug)]
pub(crate) struct Seen {
    /// The state's version.
    pub(crate) version: StateVersion,
    /// The devices, when the version moved past the one the waiter held.
    pub(crate) list: Option<DeviceList>,
    /// Whether the service is stopping.
    pub(crate) stopping: bool,
}

impl Model {
    /// Returns the state of `list` at version 0.
    pub(crate) fn new(list: DeviceList) -> Self {
        Self {
            state: Mutex::new(State {
                list,
                version: StateVersion(0),
                stopping: false,
            }),
            changed: Condvar::new(),
        }
    }

    /// Returns the state locked; a thread that panicked while holding it left a whole state,
    /// as every change is checked before it is made.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Moves the version on and rings the bell, the state locked as `state`.
    fn moved(&self, state: &mut State) {
        state.version = StateVersion(state.version.0.saturating_add(1));
        self.changed.notify_all();
    }

    /// Applies `command`; returns the version after it.
    ///
    /// # Errors
    ///
    /// The model's [`CommandError`] when it refuses the command, which then changes nothing.
    pub(crate) fn apply(&self, command: &Command) -> Result<StateVersion, CommandError> {
        let mut state = self.state();
        let changes = state.list.apply(command)?;
        if !changes.is_empty() {
            self.moved(&mut state);
        }
        Ok(state.version)
    }

    /// Marks device `id` as faulted, for `cause`; a device the list does not have is left alone.
    pub(crate) fn fault(&self, id: DeviceId, fault: Fault, cause: String) {
        let mut state = self.state();
        if state.list.fault(id, fault, cause).is_ok() {
            self.moved(&mut state);
        }
    }

    /// Returns the version and a copy of every device.
    pub(crate) fn snapshot(&self) -> (StateVersion, DeviceList) {
        let state = self.state();
        (state.version, state.list.clone())
    }

    /// Waits up to `wait` for the version to move past `since` or the service to stop.
    pub(crate) fn watch(&self, since: StateVersion, wait: Duration) -> Seen {
        let state = self.state();
        let (state, _) = self
            .changed
            .wait_timeout_while(state, wait, |state| {
                state.version <= since && !state.stopping
            })
            .unwrap_or_else(PoisonError::into_inner);
        Seen {
            version: state.version,
            list: (state.version > since).then(|| state.list.clone()),
            stopping: state.stopping,
        }
    }

    /// Returns whether the service is stopping.
    pub(crate) fn stopping(&self) -> bool {
        self.state().stopping
    }

    /// Marks the service as stopping and wakes every waiter.
    pub(crate) fn stop(&self) {
        self.state().stopping = true;
        self.changed.notify_all();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use aurion_core::{Brightness, EffectKind, Lighting};
    use aurion_proto::{Control, Device, DeviceKind, Target, Topology, Zone};

    use super::*;

    /// Returns a model of one driven light, id 1.
    ///
    /// # Panics
    ///
    /// Never: one device has no duplicate id.
    pub(crate) fn one_light() -> Model {
        let device = Device::new(
            DeviceId::new(1),
            "Light".to_owned(),
            "Test".to_owned(),
            DeviceKind::Graphics,
            Control::Driven(Lighting::of(EffectKind::Solid)),
        )
        .with_zone(Zone::new("Card".to_owned(), Topology::Single));
        Model::new(DeviceList::new(vec![device]).unwrap())
    }

    /// Checks that a command that changes something moves the version, one that changes
    /// nothing does not, and a refused one changes nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_changes_move_the_version() {
        let model = one_light();
        let dim = Command::SetBrightness {
            target: Target::Device(DeviceId::new(1)),
            brightness: Brightness::new(30).unwrap(),
        };
        assert_eq!(model.apply(&dim), Ok(StateVersion(1)));
        assert_eq!(model.apply(&dim), Ok(StateVersion(1)));
        let missing = Command::ApplyToAll {
            from: DeviceId::new(9),
        };
        assert_eq!(
            model.apply(&missing),
            Err(CommandError::UnknownDevice(DeviceId::new(9)))
        );
        model.fault(DeviceId::new(1), Fault::Lost, String::new());
        assert_eq!(model.snapshot().0, StateVersion(2));
        model.fault(DeviceId::new(9), Fault::Lost, String::new());
        assert_eq!(model.snapshot().0, StateVersion(2));
    }

    /// Checks that a watcher wakes for a change with the new state, times out with none, and
    /// wakes for a stop.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn watchers_wake_for_changes_and_stops() {
        let model = Arc::new(one_light());
        let quiet = model.watch(StateVersion(0), Duration::from_millis(10));
        assert_eq!(
            (quiet.version, quiet.list.is_none()),
            (StateVersion(0), true)
        );
        let held = Arc::clone(&model);
        let watcher =
            std::thread::spawn(move || held.watch(StateVersion(0), Duration::from_secs(5)));
        model.fault(DeviceId::new(1), Fault::NoAnswer, String::new());
        let seen = watcher.join().unwrap();
        assert_eq!(seen.version, StateVersion(1));
        assert_eq!(
            seen.list.unwrap().get(DeviceId::new(1)).unwrap().control,
            Control::Faulted {
                fault: Fault::NoAnswer,
                lighting: Lighting::of(EffectKind::Solid)
            }
        );
        model.stop();
        assert!(
            model
                .watch(StateVersion(1), Duration::from_secs(5))
                .stopping
        );
        assert!(model.stopping());
    }
}
