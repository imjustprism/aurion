//! Plain data the service sends the UI: device summaries, their zones, the colour of every LED
//! and the lighting each device is asked to show.
//!
//! These types carry no behaviour beyond keeping their own invariants: a zone always holds
//! exactly one colour per LED its topology has, a strip never holds more LEDs than its header
//! can drive, and a [`DeviceList`] never holds two devices with the same [`DeviceId`].

use std::collections::HashMap;

mod codec;
mod command;
mod message;
pub mod wire;

pub use codec::MAX_LEDS;
pub use command::{Change, Command, CommandError, Target, Was};
pub use message::{Refusal, Reply, Request, StateVersion, state_frame};

use aurion_core::layout::{self, RoomSize};
pub use aurion_core::{Brightness, DeviceId, FanCount, LedCount, Lighting, StripLength, Topology};
use aurion_core::{CountError, ProductId, Rgb8, RoomPoint, VariantArray, VendorId};

/// One independently addressed part of a device, with the current colour of each LED.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    /// The zone's name as the user sees it, such as `Port 1`.
    name: String,
    /// The label printed beside the connector on the hardware, such as `D_LED1`.
    label: Option<String>,
    /// How the zone's LEDs are laid out.
    topology: Topology,
    /// The current colour of each LED, in the order [`Topology`] documents; one per LED, none
    /// while the count is not known.
    leds: Vec<Rgb8>,
}

impl Zone {
    /// Returns a zone named `name` with every LED of `topology` off.
    #[must_use]
    pub fn new(name: String, topology: Topology) -> Self {
        Self {
            name,
            label: None,
            topology,
            leds: vec![Rgb8::BLACK; topology.led_count().unwrap_or(0)],
        }
    }

    /// Returns the zone with the label printed beside its connector set to `label`.
    #[must_use]
    pub fn with_label(mut self, label: String) -> Self {
        self.label = Some(label);
        self
    }

    /// Returns the zone's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the label printed beside the zone's connector, if the hardware has one.
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// Returns how the zone's LEDs are laid out.
    #[must_use]
    pub const fn topology(&self) -> Topology {
        self.topology
    }

    /// Returns the current colour of each LED.
    #[must_use]
    pub fn leds(&self) -> &[Rgb8] {
        &self.leds
    }

    /// Returns the LED colours for writing; the count stays fixed by the topology.
    #[must_use]
    pub fn leds_mut(&mut self) -> &mut [Rgb8] {
        &mut self.leds
    }
}

/// What kind of hardware a device is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum DeviceKind {
    /// A hub that drives chained fans.
    FanHub,
    /// A motherboard's own lighting and ARGB headers.
    Motherboard,
    /// A graphics card.
    Graphics,
}

/// Whether Aurion can change a device's light.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    /// Aurion drives the device, asking it to show this lighting.
    Driven(Lighting),
    /// Aurion sees the device but cannot change its light yet; its LED colours are not known.
    Unsupported,
    /// Aurion has a driver for the device but does not drive it now, for `fault`; `lighting`
    /// is what it was asked to show, kept for when it is driven again.
    Faulted {
        /// Why it is not driven.
        fault: Fault,
        /// The lighting it shows once driven again.
        lighting: Lighting,
    },
}

/// Why a device Aurion has a driver for is not driven.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray, thiserror::Error)]
pub enum Fault {
    /// The system would not open it.
    #[error("the system would not open it")]
    NotOpened,
    /// Another Aurion service, of this or another user, drives the devices.
    #[error("another Aurion service drives it")]
    AlreadyDriven,
    /// It answered in a way Aurion does not know; Aurion sent nothing after that answer.
    #[error("it answered in a way Aurion does not know, so Aurion stopped there")]
    UnknownReply,
    /// A write to it failed while it started.
    #[error("a write to it failed while it started")]
    WriteFailed,
    /// It did not finish starting in time.
    #[error("it did not finish starting in time")]
    NoAnswer,
    /// It stopped answering while Aurion drove it.
    #[error("it stopped answering while Aurion drove it")]
    Lost,
}

/// What the device itself shows of an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reach {
    /// Every LED its own colour, as a preview draws it.
    EveryLed,
    /// One colour for each of its zones, each a unit of this kind: an effect that is not one
    /// colour is shown as the colour at each unit's place.
    OneColourPer(Unit),
}

/// The part of a device that shows one colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray)]
pub enum Unit {
    /// A fan hub's port, with every fan on it.
    Port,
    /// A motherboard's ARGB header, with everything on it.
    Header,
    /// A whole graphics card.
    Card,
}

/// What a device needs before it lights as asked, worked out from what the service knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// Driven, with every LED count known.
    Ready,
    /// Driven, but the user has to enter how many LEDs a header's strip has.
    NeedsSetup,
    /// Seen, but Aurion cannot change its light yet.
    Unsupported,
    /// Aurion has a driver for it but does not drive it now, for this reason.
    Faulted(Fault),
}

/// Why a device cannot light as asked yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotReady {
    /// Driven, but the user has to enter how many LEDs a header's strip has.
    NeedsSetup,
    /// Seen, but Aurion cannot change its light yet.
    Unsupported,
    /// Aurion has a driver for it but does not drive it now, for this reason.
    Faulted(Fault),
}

impl From<NotReady> for Status {
    fn from(why: NotReady) -> Self {
        match why {
            NotReady::NeedsSetup => Self::NeedsSetup,
            NotReady::Unsupported => Self::Unsupported,
            NotReady::Faulted(fault) => Self::Faulted(fault),
        }
    }
}

/// How a device is identified on its bus, for the user who wants the details.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Hardware {
    /// The lighting controller chip, such as `ENE 6K77`.
    pub controller: String,
    /// The USB vendor id.
    pub vendor: VendorId,
    /// The USB product id.
    pub product: ProductId,
}

/// One device the service knows about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// The device's id; private so a [`DeviceList`] can keep ids unique.
    id: DeviceId,
    /// The product name, such as `UNI HUB SL-Infinity`.
    pub name: String,
    /// The maker, such as `Lian Li`.
    pub vendor: String,
    /// What kind of hardware it is.
    pub kind: DeviceKind,
    /// Whether Aurion drives it, and with what lighting.
    pub control: Control,
    /// Its zones, in the order the device numbers them; private so strip lengths change only
    /// through [`Device::set_strip_counts`].
    zones: Vec<Zone>,
    /// Its bus identity, when it is a USB device the service has matched.
    pub hardware: Option<Hardware>,
    /// Where its box's top-left corner sits in the layout space; `None` until it has a place,
    /// and in a [`DeviceList`] always set and inside the space.
    place: Option<RoomPoint>,
    /// What the device itself shows of an effect.
    pub reach: Reach,
    /// What a user should know of what the device shows, such as a provisional white balance.
    pub caveat: Option<String>,
    /// What went wrong, in the system's or the device's words, while it is faulted.
    cause: Option<String>,
}

impl Device {
    /// Returns a device with no zones yet; add them with [`Device::with_zone`].
    #[must_use]
    pub const fn new(
        id: DeviceId,
        name: String,
        vendor: String,
        kind: DeviceKind,
        control: Control,
    ) -> Self {
        Self {
            id,
            name,
            vendor,
            kind,
            control,
            zones: Vec::new(),
            hardware: None,
            place: None,
            reach: Reach::EveryLed,
            caveat: None,
            cause: None,
        }
    }

    /// Returns the device with `caveat` said of what it shows.
    #[must_use]
    pub fn with_caveat(mut self, caveat: String) -> Self {
        self.caveat = Some(caveat);
        self
    }

    /// Returns what went wrong, while the device is faulted.
    #[must_use]
    pub fn cause(&self) -> Option<&str> {
        self.cause.as_deref()
    }

    /// Returns the device showing only `reach` of an effect.
    #[must_use]
    pub const fn with_reach(mut self, reach: Reach) -> Self {
        self.reach = reach;
        self
    }

    /// Returns the device with its bus identity set to `hardware`.
    #[must_use]
    pub fn with_hardware(mut self, hardware: Hardware) -> Self {
        self.hardware = Some(hardware);
        self
    }

    /// Returns the device with `zone` added after its other zones.
    #[must_use]
    pub fn with_zone(mut self, zone: Zone) -> Self {
        self.zones.push(zone);
        self
    }

    /// Returns the device with its place in the layout set to `at`; a [`DeviceList`] keeps it
    /// inside the space.
    #[must_use]
    pub const fn with_place(mut self, at: RoomPoint) -> Self {
        self.place = Some(at);
        self
    }

    /// Returns where the device's box sits in the layout space, once it has a place.
    #[must_use]
    pub const fn place(&self) -> Option<RoomPoint> {
        self.place
    }

    /// Returns the box the device's zones take in the layout space.
    #[must_use]
    pub fn footprint(&self) -> RoomSize {
        layout::footprint(self.zones.iter().map(Zone::topology))
    }

    /// Returns the device's id.
    #[must_use]
    pub const fn id(&self) -> DeviceId {
        self.id
    }

    /// Returns the device's zones in order.
    #[must_use]
    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    /// Returns each zone's topology with its LED colours for writing, in zone order; the
    /// topologies and the LED counts stay as they are.
    pub fn leds_mut(&mut self) -> impl Iterator<Item = (Topology, &mut [Rgb8])> {
        self.zones
            .iter_mut()
            .map(|zone| (zone.topology, zone.leds.as_mut_slice()))
    }

    /// Returns the lighting the device is asked to show, or `None` when Aurion cannot drive it.
    #[must_use]
    pub const fn lighting(&self) -> Option<Lighting> {
        match self.control {
            Control::Driven(lighting) | Control::Faulted { lighting, .. } => Some(lighting),
            Control::Unsupported => None,
        }
    }

    /// Returns the device's lighting for writing, or `None` when Aurion cannot drive it; only
    /// [`DeviceList::apply`] writes it, through its checks.
    pub(crate) const fn lighting_mut(&mut self) -> Option<&mut Lighting> {
        match &mut self.control {
            Control::Driven(lighting) => Some(lighting),
            Control::Unsupported | Control::Faulted { .. } => None,
        }
    }

    /// Returns the lighting the device shows when it is ready to light, the one place
    /// readiness is worked out.
    ///
    /// # Errors
    ///
    /// [`NotReady::Unsupported`] when Aurion cannot drive it, and [`NotReady::NeedsSetup`]
    /// while a strip's LED count is not set.
    pub fn ready(&self) -> Result<Lighting, NotReady> {
        match self.control {
            Control::Unsupported => Err(NotReady::Unsupported),
            Control::Faulted { fault, .. } => Err(NotReady::Faulted(fault)),
            Control::Driven(_) if self.led_count().is_none() => Err(NotReady::NeedsSetup),
            Control::Driven(lighting) => Ok(lighting),
        }
    }

    /// Returns the lighting the device shows while it is ready to light; `None` while it needs
    /// setup or Aurion cannot drive it.
    #[must_use]
    pub fn ready_lighting(&self) -> Option<Lighting> {
        self.ready().ok()
    }

    /// Returns what the device needs before it lights as asked.
    #[must_use]
    pub fn status(&self) -> Status {
        self.ready().map_or_else(Status::from, |_| Status::Ready)
    }

    /// Returns how many LEDs the device has over all its zones, or `None` when a strip's
    /// length is not set.
    #[must_use]
    pub fn led_count(&self) -> Option<usize> {
        self.zones.iter().try_fold(0_usize, |total, zone| {
            Some(total.saturating_add(zone.topology.led_count()?))
        })
    }

    /// Sets the length of each strip zone, in zone order, to `counts`, and turns its LEDs off.
    ///
    /// Every count is checked before any is set, so on an error the device is unchanged.
    ///
    /// # Errors
    ///
    /// [`ProtoError::StripCountMismatch`] when `counts` does not hold one count per strip
    /// zone, and [`ProtoError::TooManyLeds`] when a count is above its header's maximum.
    pub(crate) fn set_strip_counts(&mut self, counts: &[LedCount]) -> Result<(), ProtoError> {
        let strips = self
            .zones
            .iter()
            .filter(|zone| zone.topology.strip().is_some())
            .count();
        if strips != counts.len() {
            return Err(ProtoError::StripCountMismatch {
                expected: strips,
                got: counts.len(),
            });
        }
        let lengths = self
            .zones
            .iter()
            .enumerate()
            .filter_map(|(zone, part)| Some((zone, part.topology.strip()?)))
            .zip(counts)
            .map(|((zone, length), count)| {
                length
                    .with_count(*count)
                    .map_err(
                        |CountError::TooManyLeds { count, max }| ProtoError::TooManyLeds {
                            device: self.id,
                            zone,
                            count,
                            max,
                        },
                    )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let strip_zones = self
            .zones
            .iter_mut()
            .filter(|zone| zone.topology.strip().is_some());
        for (zone, length) in strip_zones.zip(lengths) {
            zone.topology = Topology::Strip(length);
            zone.leds = vec![Rgb8::BLACK; length.count().map_or(0, LedCount::get)];
        }
        Ok(())
    }
}

/// The most devices a [`DeviceList`] holds: far past any one PC's, so a hostile list cannot
/// make placing or drawing them unbounded.
pub const MAX_DEVICES: usize = 64;
/// The most zones a device in a [`DeviceList`] may have: past the most ports or headers any
/// supported controller has.
pub const MAX_ZONES: usize = 32;

/// How far apart, in layout units, the devices the space has no free place for are put.
const CROWD_STEP: i32 = 20;

/// Why device data could not be built or changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProtoError {
    /// Two devices share one id.
    #[error("device id {} appears more than once", .0.get())]
    DuplicateDevice(DeviceId),
    /// No device has this id.
    #[error("no device has id {}", .0.get())]
    UnknownDevice(DeviceId),
    /// A strip was given more LEDs than its header can drive.
    #[error(
        "{} LEDs is more than zone {zone} of device {} drives, {}",
        count.value(),
        device.get(),
        max.value()
    )]
    TooManyLeds {
        /// The device.
        device: DeviceId,
        /// The strip's zone, by its index in the device.
        zone: usize,
        /// The count asked for.
        count: LedCount,
        /// The most the header can drive.
        max: LedCount,
    },
    /// A list was given more devices than it holds.
    #[error("{count} devices is more than the {MAX_DEVICES} a list holds")]
    TooManyDevices {
        /// The devices given.
        count: usize,
    },
    /// A device has more zones than a device may have.
    #[error("device {} has {count} zones, more than {MAX_ZONES}", device.get())]
    TooManyZones {
        /// The device.
        device: DeviceId,
        /// Its zones.
        count: usize,
    },
    /// A device was given a number of strip counts other than its number of strip zones.
    #[error("expected {expected} strip counts, got {got}")]
    StripCountMismatch {
        /// The device's strip zones.
        expected: usize,
        /// The counts given.
        got: usize,
    },
}

/// One device of a [`DeviceList`], open only for changes that keep the list's promises.
///
/// Those are its lighting, its LED colours and its strip counts. It reads as a [`Device`] but
/// cannot be replaced, so its id stays unique and its place stays inside the layout space; a
/// device handed out whole could be swapped for one with another's id:
///
/// ```compile_fail,E0594
/// use aurion_proto::{Control, Device, DeviceId, DeviceKind, DeviceList};
/// let one = |id| Device::new(DeviceId::new(id), String::new(), String::new(),
///     DeviceKind::Graphics, Control::Unsupported);
/// let mut list = DeviceList::new(vec![one(1), one(2)]).unwrap();
/// *list.get_mut(DeviceId::new(1)).unwrap() = one(2);
/// ```
#[derive(Debug)]
pub struct DeviceMut<'a>(&'a mut Device);

impl std::ops::Deref for DeviceMut<'_> {
    type Target = Device;

    fn deref(&self) -> &Device {
        self.0
    }
}

impl DeviceMut<'_> {
    /// Returns the device's lighting for writing, or `None` when Aurion cannot drive it; only
    /// [`DeviceList::apply`] writes it, through its checks.
    pub(crate) const fn lighting_mut(&mut self) -> Option<&mut Lighting> {
        self.0.lighting_mut()
    }

    /// Returns each zone's topology with its LED colours for writing, as
    /// [`Device::leds_mut`] does.
    pub fn leds_mut(&mut self) -> impl Iterator<Item = (Topology, &mut [Rgb8])> {
        self.0.leds_mut()
    }
}

/// Every device the service knows about, each id once.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DeviceList {
    /// The devices in the order the service lists them.
    devices: Vec<Device>,
    /// Each device's position in `devices`, by id; built with the list, which never adds or
    /// removes a device afterwards.
    index: HashMap<DeviceId, usize>,
    /// The devices the space had no free place for, in the order they were placed.
    crowded: Vec<DeviceId>,
    /// The layout space: [`layout::SPACE`], grown to hold the largest device box.
    space: RoomSize,
}

impl DeviceList {
    /// Returns the list of `devices`.
    ///
    /// Every device ends up with a place inside the layout space: one given is kept inside it,
    /// and one without a place gets the first free one.
    ///
    /// # Errors
    ///
    /// [`ProtoError::TooManyDevices`] past [`MAX_DEVICES`], [`ProtoError::TooManyZones`] for a
    /// device past [`MAX_ZONES`], and [`ProtoError::DuplicateDevice`] when two devices share an
    /// id.
    pub fn new(devices: Vec<Device>) -> Result<Self, ProtoError> {
        if devices.len() > MAX_DEVICES {
            return Err(ProtoError::TooManyDevices {
                count: devices.len(),
            });
        }
        if let Some(crowded) = devices.iter().find(|device| device.zones.len() > MAX_ZONES) {
            return Err(ProtoError::TooManyZones {
                device: crowded.id,
                count: crowded.zones.len(),
            });
        }
        let mut index = HashMap::with_capacity(devices.len());
        for (at, device) in devices.iter().enumerate() {
            if index.insert(device.id, at).is_some() {
                return Err(ProtoError::DuplicateDevice(device.id));
            }
        }
        let mut list = Self {
            devices,
            index,
            crowded: Vec::new(),
            space: layout::SPACE,
        };
        list.place_all();
        Ok(list)
    }

    /// Keeps every place inside the layout space and gives each device without one a place.
    ///
    /// When no device has a place, they are spread over the space as [`layout::spread`] lays
    /// them out; otherwise each without one, in list order, gets the first free place. A device
    /// for which the space has no free place is put at a staggered corner place and named in
    /// [`DeviceList::crowded`], never stacked silently on another.
    fn place_all(&mut self) {
        self.crowded.clear();
        self.space = layout::space_for(self.devices.iter().map(Device::footprint));
        let space = self.space;
        if self.devices.iter().all(|device| device.place.is_none()) {
            let sizes: Vec<RoomSize> = self.devices.iter().map(Device::footprint).collect();
            if let Some(spots) = layout::spread(&sizes, space) {
                for (device, at) in self.devices.iter_mut().zip(spots) {
                    device.place = Some(at);
                }
                return;
            }
        }
        let mut taken: Vec<(RoomPoint, RoomSize)> = self
            .devices
            .iter()
            .filter_map(|device| {
                let size = device.footprint();
                device
                    .place
                    .map(|at| (layout::clamp(at, size, space), size))
            })
            .collect();
        for device in &mut self.devices {
            let size = device.footprint();
            if let Some(at) = device.place {
                device.place = Some(layout::clamp(at, size, space));
                continue;
            }
            let free = layout::free_place(size, &taken, space).unwrap_or_else(|| {
                let step = i32::try_from(self.crowded.len())
                    .unwrap_or(0)
                    .saturating_mul(CROWD_STEP);
                self.crowded.push(device.id);
                layout::clamp(RoomPoint::new(step, step), size, space)
            });
            taken.push((free, size));
            device.place = Some(free);
        }
    }

    /// Returns the layout space: [`layout::SPACE`], grown to hold the largest device box.
    #[must_use]
    pub const fn space(&self) -> RoomSize {
        self.space
    }

    /// Returns the devices the layout space had no free place for when they were placed,
    /// which overlap others until moved.
    #[must_use]
    pub fn crowded(&self) -> &[DeviceId] {
        &self.crowded
    }

    /// Places every device afresh, as a list given no places does, and returns each device
    /// with the place it had before.
    pub(crate) fn reset_places(&mut self) -> Vec<(DeviceId, RoomPoint)> {
        let before: Vec<(DeviceId, RoomPoint)> = self
            .devices
            .iter()
            .filter_map(|device| Some((device.id, device.place?)))
            .collect();
        for device in &mut self.devices {
            device.place = None;
        }
        self.place_all();
        before
    }

    /// Moves device `id` to `at`, kept inside the layout space.
    ///
    /// # Errors
    ///
    /// [`ProtoError::UnknownDevice`] when the list has no device `id`.
    pub(crate) fn set_place(&mut self, id: DeviceId, at: RoomPoint) -> Result<(), ProtoError> {
        let space = self.space;
        let device = self.found_mut(id)?;
        device.place = Some(layout::clamp(at, device.footprint(), space));
        self.crowded.retain(|crowded| *crowded != id);
        Ok(())
    }

    /// Sets the strip lengths of device `id` as [`Device::set_strip_counts`] does, then sizes
    /// the space to the boxes again and keeps every box inside it.
    ///
    /// # Errors
    ///
    /// [`ProtoError::UnknownDevice`] when the list has no device `id`, and the errors of
    /// [`Device::set_strip_counts`].
    pub(crate) fn set_strip_counts(
        &mut self,
        id: DeviceId,
        counts: &[LedCount],
    ) -> Result<(), ProtoError> {
        self.found_mut(id)?.set_strip_counts(counts)?;
        self.space = layout::space_for(self.devices.iter().map(Device::footprint));
        let space = self.space;
        for device in &mut self.devices {
            let size = device.footprint();
            device.place = device.place.map(|at| layout::clamp(at, size, space));
        }
        Ok(())
    }

    /// Returns device `id` whole, for the list's own checked changes.
    ///
    /// # Errors
    ///
    /// [`ProtoError::UnknownDevice`] when the list has no device `id`.
    fn found_mut(&mut self, id: DeviceId) -> Result<&mut Device, ProtoError> {
        self.index
            .get(&id)
            .and_then(|at| self.devices.get_mut(*at))
            .ok_or(ProtoError::UnknownDevice(id))
    }

    /// Marks device `id` as not driven, for `fault`, because of `cause`; a driven device keeps
    /// its lighting for when it is driven again, and one Aurion cannot drive stays as it is.
    ///
    /// # Errors
    ///
    /// [`ProtoError::UnknownDevice`] when the list has no device `id`.
    pub fn fault(&mut self, id: DeviceId, fault: Fault, cause: String) -> Result<(), ProtoError> {
        let device = self.found_mut(id)?;
        let lighting = match device.control {
            Control::Driven(lighting) | Control::Faulted { lighting, .. } => lighting,
            Control::Unsupported => return Ok(()),
        };
        device.control = Control::Faulted { fault, lighting };
        device.cause = Some(cause);
        Ok(())
    }

    /// Drives device `id` again with the lighting it kept; returns whether it was faulted.
    ///
    /// # Errors
    ///
    /// [`ProtoError::UnknownDevice`] when the list has no device `id`.
    pub fn revive(&mut self, id: DeviceId) -> Result<bool, ProtoError> {
        let device = self.found_mut(id)?;
        let Control::Faulted { lighting, .. } = device.control else {
            return Ok(false);
        };
        device.control = Control::Driven(lighting);
        device.cause = None;
        Ok(true)
    }

    /// Puts `device` in place of the device with its id, keeping that device's place and the
    /// lighting it was asked to show; its zones, names and control come from `device`.
    ///
    /// # Errors
    ///
    /// [`ProtoError::UnknownDevice`] when the list has no device of its id,
    /// [`ProtoError::TooManyZones`] past [`MAX_ZONES`]; the list is then unchanged.
    pub fn renew(&mut self, mut device: Device) -> Result<(), ProtoError> {
        if device.zones.len() > MAX_ZONES {
            return Err(ProtoError::TooManyZones {
                device: device.id,
                count: device.zones.len(),
            });
        }
        let old = self.found_mut(device.id)?;
        if let (Control::Driven(fresh), Some(kept)) = (&mut device.control, old.lighting()) {
            *fresh = kept;
        }
        device.place = old.place;
        *old = device;
        let space = layout::space_for(self.devices.iter().map(Device::footprint));
        self.space = space;
        for each in &mut self.devices {
            let size = each.footprint();
            each.place = each.place.map(|at| layout::clamp(at, size, space));
        }
        Ok(())
    }

    /// Adds `device` after the others, at the first free place when it has none.
    ///
    /// # Errors
    ///
    /// [`ProtoError::DuplicateDevice`] when the list has its id, [`ProtoError::TooManyDevices`]
    /// past [`MAX_DEVICES`], [`ProtoError::TooManyZones`] past [`MAX_ZONES`]; the list is then
    /// unchanged.
    pub fn add(&mut self, device: Device) -> Result<(), ProtoError> {
        if self.index.contains_key(&device.id) {
            return Err(ProtoError::DuplicateDevice(device.id));
        }
        if self.devices.len() >= MAX_DEVICES {
            return Err(ProtoError::TooManyDevices {
                count: self.devices.len().saturating_add(1),
            });
        }
        if device.zones.len() > MAX_ZONES {
            return Err(ProtoError::TooManyZones {
                device: device.id,
                count: device.zones.len(),
            });
        }
        self.index.insert(device.id, self.devices.len());
        self.devices.push(device);
        self.place_all();
        Ok(())
    }

    /// Returns the devices in order.
    #[must_use]
    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    /// Returns the devices in order, for updating their lighting or LED colours.
    pub fn devices_mut(&mut self) -> impl Iterator<Item = DeviceMut<'_>> {
        self.devices.iter_mut().map(DeviceMut)
    }

    /// Returns the device with id `id`, if the list has it.
    #[must_use]
    pub fn get(&self, id: DeviceId) -> Option<&Device> {
        self.index.get(&id).and_then(|at| self.devices.get(*at))
    }

    /// Returns the device with id `id` for writing, if the list has it.
    pub fn get_mut(&mut self, id: DeviceId) -> Option<DeviceMut<'_>> {
        self.index
            .get(&id)
            .and_then(|at| self.devices.get_mut(*at))
            .map(DeviceMut)
    }
}

#[cfg(test)]
mod tests;
