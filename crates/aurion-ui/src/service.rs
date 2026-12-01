//! The window's end of the link to the lighting service: the devices and their state come from
//! the service, and every change goes to it as a [`Command`]; the app never touches a device.
//!
//! A command is applied to the window's own copy at once, so the controls answer without a
//! round trip, and sent to the service by the link thread ([`crate::link`]). A state from the
//! service that arrives while commands are on their way, or that is older than the last one the
//! service took, is held or dropped, so a slider never jumps back. "Look again" asks the service
//! to look for devices again, or links again when the link failed.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender};

use aurion_proto::{Command, Device, DeviceId, DeviceList, StateVersion};
use gpui_kit::{Context, Task, Window};

use crate::app::Lights;
pub(crate) use crate::link::Link;
use crate::link::{self, Ask, Event, LinkError};
use crate::workspace::Row;
use crate::{report, sample};

/// Asks and events that may wait between the window and the link thread.
const QUEUE: usize = 64;

/// Returns where the devices come from as Settings > About says it.
pub(crate) const fn source(link: &Link) -> &'static str {
    match link {
        Link::Samples => "Samples",
        Link::Connecting => "The lighting service, connecting",
        Link::Connected => "The lighting service",
        Link::Failed(_) => "The lighting service, not reachable",
    }
}

/// The window's end of the link.
#[derive(Debug)]
pub(crate) struct Service {
    /// How the link is going.
    link: Link,
    /// Where asks go, while linked.
    asks: Option<SyncSender<Ask>>,
    /// The commands sent and not yet answered.
    pending: Arc<AtomicUsize>,
    /// The newest state not shown yet.
    latest: Option<(StateVersion, DeviceList)>,
    /// The version shown, once one is.
    shown: Option<StateVersion>,
    /// The version after the last ask the service took; an older state is out of date.
    applied: StateVersion,
    /// The task that hands the link's events to the window.
    _events: Option<Task<()>>,
}

impl Service {
    /// Returns the end of a window that shows the sample devices.
    pub(crate) fn samples() -> Self {
        Self::linked(Link::Samples, None, None)
    }

    /// Returns an end in `link`, sending asks to `asks`, its events handed over by `events`.
    fn linked(link: Link, asks: Option<SyncSender<Ask>>, events: Option<Task<()>>) -> Self {
        Self {
            link,
            asks,
            pending: Arc::default(),
            latest: None,
            shown: None,
            applied: StateVersion(0),
            _events: events,
        }
    }

    /// Returns how the link is going.
    pub(crate) const fn link(&self) -> &Link {
        &self.link
    }

    /// Sends `command`, already applied to the window's copy, to the service.
    pub(crate) fn send(&self, command: &Command) {
        let Some(asks) = &self.asks else {
            return;
        };
        self.pending.fetch_add(1, Ordering::AcqRel);
        if asks.try_send(Ask::Apply(command.clone())).is_err() {
            self.pending.fetch_sub(1, Ordering::AcqRel);
            report(
                &"a change was not sent to the service; the next state from it shows what it holds",
            );
        }
    }

    /// Asks the service to look for devices again; returns whether the ask went.
    fn rescan(&self) -> bool {
        self.asks
            .as_ref()
            .is_some_and(|asks| asks.try_send(Ask::Rescan).is_ok())
    }

    /// Records that the link failed: nothing more is sent or shown from it.
    fn fail(&mut self, link: Link) {
        self.link = link;
        self.asks = None;
        self.latest = None;
        self.pending.store(0, Ordering::Release);
    }

    /// Records that the service took an ask and is now at `version`.
    fn took(&mut self, version: StateVersion) {
        self.applied = self.applied.max(version);
    }

    /// Returns the newest state to show, once no command is on its way; a state older than the
    /// last one shown or than the last ask the service took is dropped.
    fn showable(&mut self) -> Option<(StateVersion, DeviceList)> {
        if self.pending.load(Ordering::Acquire) > 0 {
            return None;
        }
        let (version, devices) = self.latest.take()?;
        let stale = version < self.applied || self.shown.is_some_and(|shown| version < shown);
        if stale {
            return None;
        }
        self.shown = Some(version);
        Some((version, devices))
    }
}

impl Lights {
    /// Links the window to the service: starts the link thread and hands its events to the
    /// window as they come.
    pub(crate) fn link_service(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        let (events, inbox) = async_channel::bounded(QUEUE);
        let (asks, outbox) = mpsc::sync_channel(QUEUE);
        let pending = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&pending);
        let started = std::thread::Builder::new()
            .name("aurion-link".to_owned())
            .spawn(move || link::run(&events, &outbox, &counted));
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
        let link = match started {
            Ok(_) => Link::Connecting,
            Err(why) => Link::Failed(LinkError::Start(why).to_string()),
        };
        self.service = Service::linked(link, Some(asks), Some(task));
        self.service.pending = pending;
        cx.notify();
    }

    /// Takes one event of the link, and repaints when it changed what the window shows.
    fn on_service(&mut self, event: Event, window: &mut Window, cx: &mut Context<'_, Self>) {
        let changed = match event {
            Event::State(version, devices) => {
                self.service.latest = Some((version, devices));
                self.show_latest(window, cx)
            }
            Event::Applied(version) => {
                self.service.took(version);
                self.show_latest(window, cx)
            }
            Event::Refused(error) => {
                self.refusal = Some(error);
                self.show_latest(window, cx);
                true
            }
            Event::Link(link) => {
                self.on_link(link, window, cx);
                true
            }
        };
        if changed {
            cx.notify();
        }
    }

    /// Takes how the link is going; a link that failed drops the devices it showed, whose
    /// state is no longer known, so the stage says why and offers to look again.
    fn on_link(&mut self, link: Link, window: &mut Window, cx: &mut Context<'_, Self>) {
        match link {
            Link::Failed(_) => {
                self.service.fail(link);
                self.model
                    .update(cx, |model, _| *model = DeviceList::default());
                self.select(Row::All, window, cx);
            }
            Link::Samples | Link::Connecting | Link::Connected => self.service.link = link,
        }
    }

    /// Shows the newest state from the service when it may be shown, keeping the selection
    /// when its device is still there; returns whether it showed one.
    fn show_latest(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        let first = self.service.shown.is_none();
        let Some((_, devices)) = self.service.showable() else {
            return false;
        };
        let gone = match self.row {
            Row::Device(id) | Row::Zone(id, _) => devices.get(id).is_none(),
            Row::All => false,
        };
        if first {
            self.expanded = several_zones(&devices);
        } else {
            let new = newly_seen(self.model.read(cx), &devices);
            self.expanded.extend(new);
        }
        self.use_on = crate::lighting::kept_target(self.use_on, &devices);
        self.model.update(cx, |model, _| *model = devices);
        if gone {
            self.select(Row::All, window, cx);
        }
        self.sync_controls(window, cx);
        true
    }

    /// Looks for the devices again: the samples afresh; or asks the service to look again,
    /// linking again first when the link failed.
    pub(crate) fn look_again(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.service.link {
            Link::Samples => {}
            Link::Connected if self.service.rescan() => return,
            Link::Connecting | Link::Connected | Link::Failed(_) => {
                self.link_service(window, cx);
                return;
            }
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
pub(crate) fn several_zones(list: &DeviceList) -> HashSet<DeviceId> {
    list.devices()
        .iter()
        .filter(|device| device.zones().len() > 1)
        .map(Device::id)
        .collect()
}

/// Returns the devices of `now` with several zones that `before` did not list, which start
/// expanded as the first state's do, so a hub plugged in later shows its ports.
pub(crate) fn newly_seen(before: &DeviceList, now: &DeviceList) -> HashSet<DeviceId> {
    several_zones(now)
        .into_iter()
        .filter(|id| before.get(*id).is_none())
        .collect()
}

#[cfg(test)]
mod tests {
    use aurion_proto::Target;

    use super::*;

    /// Checks a hub that comes after the first state: it starts expanded and its ports show,
    /// and a device already listed keeps how the user left it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_hub_plugged_in_later_shows_its_ports() {
        let empty = DeviceList::default();
        let now = sample::devices().unwrap();
        let hub = DeviceId::new(1);
        let new = newly_seen(&empty, &now);
        assert_eq!(new, HashSet::from([hub, DeviceId::new(2)]));
        let hub_device = now.get(hub).unwrap();
        assert!(crate::workspace::units_shown(hub_device, &new));
        assert!(newly_seen(&now, &now).is_empty());
    }

    /// Returns a linked end whose asks go to a queue the test holds.
    fn linked() -> (Service, mpsc::Receiver<Ask>) {
        let (asks, outbox) = mpsc::sync_channel(QUEUE);
        (Service::linked(Link::Connected, Some(asks), None), outbox)
    }

    /// Returns a command that changes nothing in particular.
    const fn reset() -> Command {
        Command::ResetLayout
    }

    /// Checks that after a failed link nothing is sent or held, and a command sent then leaves
    /// nothing pending.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_failed_link_sends_nothing_more() {
        let (mut service, outbox) = linked();
        service.send(&reset());
        assert_eq!(service.pending.load(Ordering::Acquire), 1);
        service.latest = Some((StateVersion(3), DeviceList::default()));
        service.fail(Link::Failed("gone".to_owned()));
        assert!(service.asks.is_none() && service.latest.is_none());
        service.send(&reset());
        assert_eq!(service.pending.load(Ordering::Acquire), 0);
        assert_eq!(outbox.try_iter().count(), 1);
        assert!(!service.rescan());
    }

    /// Checks when a state is shown: never while a command is on its way, never when older
    /// than the last ask the service took or the state shown, else the newest.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_a_current_state_is_shown() {
        let (mut service, _outbox) = linked();
        let state = |version| Some((StateVersion(version), DeviceList::default()));
        service.send(&Command::SetBrightness {
            target: Target::AllDevices,
            brightness: aurion_proto::Brightness::FULL,
        });
        service.latest = state(11);
        assert!(service.showable().is_none());
        service.pending.store(0, Ordering::Release);
        service.took(StateVersion(12));
        assert!(
            service.showable().is_none(),
            "v11 predates the v12 the service took"
        );
        service.latest = state(12);
        assert_eq!(
            service.showable().map(|(version, _)| version),
            Some(StateVersion(12))
        );
        service.latest = state(10);
        assert!(service.showable().is_none());
        service.latest = state(13);
        assert_eq!(
            service.showable().map(|(version, _)| version),
            Some(StateVersion(13))
        );
    }
}
