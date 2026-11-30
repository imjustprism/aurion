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
pub use message::{Refusal, Reply, Request, StateVersion};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray)]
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
    /// Aurion has a driver for the device but cannot drive it, for this reason.
    Faulted(Fault),
}

/// Why a device Aurion has a driver for is not driven.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray, thiserror::Error)]
pub enum Fault {
    /// The system would not open it; another program may hold it.
    #[error("the system would not open it; another program may hold it")]
    NotOpened,
    /// It answered in a way Aurion does not know, so nothing was written to it.
    #[error("it answered in a way Aurion does not know, so nothing was sent")]
    UnknownReply,
    /// It did not finish starting in time.
    #[error("it did not answer in time")]
    NoAnswer,
    /// It stopped answering while Aurion drove it.
    #[error("it stopped answering")]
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
}

/// Why a device cannot light as asked yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotReady {
    /// Driven, but the user has to enter how many LEDs a header's strip has.
    NeedsSetup,
    /// Seen, but Aurion cannot change its light yet.
    Unsupported,
}

impl From<NotReady> for Status {
    fn from(why: NotReady) -> Self {
        match why {
            NotReady::NeedsSetup => Self::NeedsSetup,
            NotReady::Unsupported => Self::Unsupported,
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
        }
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
            Control::Driven(lighting) => Some(lighting),
            Control::Unsupported | Control::Faulted(_) => None,
        }
    }

    /// Returns the device's lighting for writing, or `None` when Aurion cannot drive it; only
    /// [`DeviceList::apply`] writes it, through its checks.
    pub(crate) const fn lighting_mut(&mut self) -> Option<&mut Lighting> {
        match &mut self.control {
            Control::Driven(lighting) => Some(lighting),
            Control::Unsupported | Control::Faulted(_) => None,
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
            Control::Unsupported | Control::Faulted(_) => Err(NotReady::Unsupported),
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
        let device = self
            .index
            .get(&id)
            .and_then(|position| self.devices.get_mut(*position))
            .ok_or(ProtoError::UnknownDevice(id))?;
        device.place = Some(layout::clamp(at, device.footprint(), self.space));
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
        self.index
            .get(&id)
            .and_then(|at| self.devices.get_mut(*at))
            .ok_or(ProtoError::UnknownDevice(id))?
            .set_strip_counts(counts)?;
        self.space = layout::space_for(self.devices.iter().map(Device::footprint));
        let space = self.space;
        for device in &mut self.devices {
            let size = device.footprint();
            device.place = device.place.map(|at| layout::clamp(at, size, space));
        }
        Ok(())
    }

    /// Marks device `id` as not driven, for `fault`; its lighting is dropped.
    ///
    /// # Errors
    ///
    /// [`ProtoError::UnknownDevice`] when the list has no device `id`.
    pub fn fault(&mut self, id: DeviceId, fault: Fault) -> Result<(), ProtoError> {
        let device = self
            .index
            .get(&id)
            .and_then(|at| self.devices.get_mut(*at))
            .ok_or(ProtoError::UnknownDevice(id))?;
        device.control = Control::Faulted(fault);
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
mod tests {
    use super::*;

    /// Returns a driven device with id `id` and no zones.
    fn bare(id: u32) -> Device {
        Device::new(
            DeviceId::new(id),
            "Board".to_owned(),
            "Test".to_owned(),
            DeviceKind::Motherboard,
            Control::Driven(Lighting::of(aurion_core::EffectKind::Solid)),
        )
    }

    /// Returns a driven device with id `id` and one strip of `leds` LEDs on a 1024 header.
    ///
    /// # Panics
    ///
    /// When `leds` is above 1024.
    fn device(id: u32, leds: u16) -> Device {
        let length = StripLength::unset(LedCount::clamped(1024))
            .with_count(LedCount::clamped(leds))
            .unwrap();
        bare(id).with_zone(Zone::new("Header".to_owned(), Topology::Strip(length)))
    }

    /// Returns a device with two unset strips on headers of at most 10 and 20 LEDs, then a
    /// single zone.
    fn unset_board() -> Device {
        bare(4)
            .with_zone(Zone::new(
                "Header 1".to_owned(),
                Topology::Strip(StripLength::unset(LedCount::clamped(10))),
            ))
            .with_zone(Zone::new(
                "Header 2".to_owned(),
                Topology::Strip(StripLength::unset(LedCount::clamped(20))),
            ))
            .with_zone(Zone::new("Logo".to_owned(), Topology::Single))
    }

    /// Checks that a faulted device is not ready, takes no lighting command, and that only a
    /// listed device can be faulted.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_faulted_device_takes_no_lighting() {
        let mut list = DeviceList::new(vec![device(1, 10), device(2, 10)]).unwrap();
        list.fault(DeviceId::new(1), Fault::Lost).unwrap();
        let faulted = list.get(DeviceId::new(1)).unwrap();
        assert_eq!(faulted.control, Control::Faulted(Fault::Lost));
        assert_eq!(faulted.status(), Status::Unsupported);
        assert_eq!(faulted.lighting(), None);
        let refused = list.apply(&Command::SetBrightness {
            target: Target::Device(DeviceId::new(1)),
            brightness: Brightness::FULL,
        });
        assert_eq!(refused, Err(CommandError::NotDrivable(DeviceId::new(1))));
        assert_eq!(
            list.fault(DeviceId::new(9), Fault::NotOpened),
            Err(ProtoError::UnknownDevice(DeviceId::new(9)))
        );
        assert_eq!(list.get(DeviceId::new(2)).unwrap().status(), Status::Ready);
    }

    /// Checks that a fan zone holds one colour per LED over every fan and both rings.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn fan_zone_sizes_its_leds_from_the_topology() {
        let zone = Zone::new(
            "Port 1".to_owned(),
            Topology::Fans {
                fans: FanCount::new(3).unwrap(),
                inner: LedCount::clamped(8),
                outer: LedCount::clamped(12),
            },
        );
        assert_eq!(zone.leds().len(), 60);
        assert_eq!(Topology::Single.led_count(), Some(1));
    }

    /// Checks that a device counts the LEDs of every zone, and has no count while a strip's
    /// length is not set.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn device_counts_leds_over_its_zones() {
        let device = device(1, 10).with_zone(Zone::new("GPU".to_owned(), Topology::Single));
        assert_eq!(device.led_count(), Some(11));
        assert_eq!(unset_board().led_count(), None);
    }

    /// Checks that only a ready device gives its lighting as ready: not before its strips are
    /// set, and never when it cannot be driven.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_a_ready_device_gives_ready_lighting() {
        let mut board = unset_board();
        assert_eq!(board.ready_lighting(), None);
        board
            .set_strip_counts(&[LedCount::clamped(3), LedCount::clamped(0)])
            .unwrap();
        assert_eq!(
            board.ready_lighting(),
            Some(Lighting::of(aurion_core::EffectKind::Solid))
        );
        board.control = Control::Unsupported;
        assert_eq!(board.ready_lighting(), None);
    }

    /// Checks that a driven device needs setup until its strips are set, and that an
    /// unsupported one says so whatever its zones.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn status_follows_control_and_strip_lengths() {
        let mut board = unset_board();
        assert_eq!(board.status(), Status::NeedsSetup);
        assert_eq!(board.ready(), Err(NotReady::NeedsSetup));
        board
            .set_strip_counts(&[LedCount::clamped(3), LedCount::clamped(0)])
            .unwrap();
        assert_eq!(board.status(), Status::Ready);
        board.control = Control::Unsupported;
        assert_eq!(board.status(), Status::Unsupported);
        assert_eq!(board.ready(), Err(NotReady::Unsupported));
        assert_eq!(board.lighting(), None);
    }

    /// Checks that setting strip counts sizes each strip, in zone order, and leaves the
    /// single zone alone.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn strip_counts_size_each_strip_in_order() {
        let mut board = unset_board();
        board
            .set_strip_counts(&[LedCount::clamped(3), LedCount::clamped(17)])
            .unwrap();
        let sizes: Vec<usize> = board.zones().iter().map(|zone| zone.leds().len()).collect();
        assert_eq!(sizes, vec![3, 17, 1]);
        assert_eq!(board.led_count(), Some(21));
    }

    /// Checks that one count over its header's maximum leaves every strip unchanged.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_bad_strip_count_changes_nothing() {
        let mut board = unset_board();
        let before = board.clone();
        assert_eq!(
            board.set_strip_counts(&[LedCount::clamped(3), LedCount::clamped(21)]),
            Err(ProtoError::TooManyLeds {
                device: DeviceId::new(4),
                zone: 1,
                count: LedCount::clamped(21),
                max: LedCount::clamped(20)
            })
        );
        assert_eq!(board, before);
    }

    /// Checks that the wrong number of strip counts is refused and named.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn strip_counts_must_match_the_strips() {
        let mut board = unset_board();
        assert_eq!(
            board.set_strip_counts(&[LedCount::clamped(3)]),
            Err(ProtoError::StripCountMismatch {
                expected: 2,
                got: 1
            })
        );
        assert_eq!(board.status(), Status::NeedsSetup);
    }

    /// Checks that a zone keeps the label printed beside its connector.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn zone_keeps_its_printed_label() {
        let zone =
            Zone::new("Header 1".to_owned(), Topology::Single).with_label("D_LED1".to_owned());
        assert_eq!(zone.label(), Some("D_LED1"));
        assert_eq!(Zone::new("P".to_owned(), Topology::Single).label(), None);
    }

    /// Checks that a list refuses two devices with one id and names that id.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn list_refuses_a_duplicate_id() {
        let error = DeviceList::new(vec![device(1, 4), device(2, 4), device(1, 5)]);
        assert_eq!(error, Err(ProtoError::DuplicateDevice(DeviceId::new(1))));
    }

    /// Checks the caps: one device past the most a list holds, and one zone past the most a
    /// device may have, are each refused and named; the most of each is taken.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn lists_refuse_too_many_devices_or_zones() {
        let many = |count: u32| (1..=count).map(bare).collect::<Vec<_>>();
        assert!(DeviceList::new(many(64)).is_ok());
        assert_eq!(
            DeviceList::new(many(65)),
            Err(ProtoError::TooManyDevices { count: 65 })
        );
        let zones = |count: usize| {
            (0..count).fold(bare(7), |device, _| {
                device.with_zone(Zone::new("Z".to_owned(), Topology::Single))
            })
        };
        assert!(DeviceList::new(vec![zones(32)]).is_ok());
        assert_eq!(
            DeviceList::new(vec![bare(1), zones(33)]),
            Err(ProtoError::TooManyZones {
                device: DeviceId::new(7),
                count: 33
            })
        );
    }

    /// Checks that a list finds a device by id and not a missing one.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn list_finds_devices_by_id() {
        let list = DeviceList::new(vec![device(7, 4), device(9, 5)]).unwrap();
        assert_eq!(
            list.get(DeviceId::new(9)).and_then(Device::led_count),
            Some(5)
        );
        assert!(list.get(DeviceId::new(8)).is_none());
    }

    /// Returns a device with id `id` and one strip of 10 LEDs: a 160 by 14 box.
    ///
    /// # Panics
    ///
    /// Never: 10 LEDs fit a 1024 header.
    fn strip_device(id: u32) -> Device {
        device(id, 10)
    }

    /// Checks that a list given no places spreads its devices over the space: four strips
    /// take the four cells of a two by two grid, each centred in its cell.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn devices_without_places_are_spread() {
        let list = DeviceList::new((1..=4).map(strip_device).collect()).unwrap();
        let places: Vec<Option<RoomPoint>> = list.devices().iter().map(Device::place).collect();
        assert_eq!(
            places,
            vec![
                Some(RoomPoint::new(60, 93)),
                Some(RoomPoint::new(340, 93)),
                Some(RoomPoint::new(60, 293)),
                Some(RoomPoint::new(340, 293)),
            ]
        );
        assert_eq!(list.crowded(), &[]);
    }

    /// Checks a full space: a device the space has no free place for is placed apart from the
    /// corner and named as crowded, and moving it takes the name off.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_device_with_no_room_is_named() {
        let tall = |id: u32, at: RoomPoint| {
            bare(id)
                .with_zone(Zone::new(
                    "Fans".to_owned(),
                    Topology::Fans {
                        fans: FanCount::new(9).unwrap(),
                        inner: LedCount::clamped(8),
                        outer: LedCount::clamped(12),
                    },
                ))
                .with_place(at)
        };
        let full = vec![
            tall(1, RoomPoint::new(0, 0)),
            tall(2, RoomPoint::new(150, 0)),
            tall(3, RoomPoint::new(300, 0)),
            tall(4, RoomPoint::new(450, 0)),
            strip_device(5),
            strip_device(6),
        ];
        let mut list = DeviceList::new(full).unwrap();
        assert_eq!(list.crowded(), &[DeviceId::new(5), DeviceId::new(6)]);
        assert_eq!(
            list.get(DeviceId::new(6)).and_then(Device::place),
            Some(RoomPoint::new(20, 20))
        );
        list.set_place(DeviceId::new(5), RoomPoint::new(9, 9))
            .unwrap();
        assert_eq!(list.crowded(), &[DeviceId::new(6)]);
    }

    /// Checks a box taller than the least space: a zone of sixteen fans grows the space.
    ///
    /// The space grows to 632 units, the box stays inside however far it is moved, and a
    /// longer strip on another device grows nothing it does not need to.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_space_grows_to_hold_a_tall_zone() {
        let tall = bare(1).with_zone(Zone::new(
            "Fans".to_owned(),
            Topology::Fans {
                fans: FanCount::new(16).unwrap(),
                inner: LedCount::clamped(8),
                outer: LedCount::clamped(12),
            },
        ));
        let mut list = DeviceList::new(vec![tall, unset_board()]).unwrap();
        assert_eq!(list.space(), RoomSize::new(560, 632).unwrap());
        list.set_place(DeviceId::new(1), RoomPoint::new(9000, 9000))
            .unwrap();
        assert_eq!(
            list.get(DeviceId::new(1)).and_then(Device::place),
            Some(RoomPoint::new(528, 0))
        );
        list.set_strip_counts(
            DeviceId::new(4),
            &[LedCount::clamped(10), LedCount::clamped(20)],
        )
        .unwrap();
        assert_eq!(list.space(), RoomSize::new(560, 632).unwrap());
    }

    /// Checks that a device arriving later gets a free place, not the corner another holds.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_late_device_lands_clear_of_the_others() {
        let placed = strip_device(1).with_place(RoomPoint::new(0, 0));
        let list = DeviceList::new(vec![placed, strip_device(2)]).unwrap();
        assert_eq!(
            list.get(DeviceId::new(2)).and_then(Device::place),
            Some(RoomPoint::new(0, 80))
        );
    }

    /// Checks that a move past the right and bottom edges stops with the box inside the space,
    /// one past the top-left stops at the corner, and an unknown device is refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn places_stay_inside_the_space() {
        let mut list = DeviceList::new(vec![strip_device(1)]).unwrap();
        let id = DeviceId::new(1);
        list.set_place(id, RoomPoint::new(5000, 5000)).unwrap();
        assert_eq!(
            list.get(id).and_then(Device::place),
            Some(RoomPoint::new(400, 386))
        );
        list.set_place(id, RoomPoint::new(-7, -9)).unwrap();
        assert_eq!(
            list.get(id).and_then(Device::place),
            Some(RoomPoint::new(0, 0))
        );
        let far = strip_device(2).with_place(RoomPoint::new(999, 999));
        let kept = DeviceList::new(vec![far]).unwrap();
        assert_eq!(
            kept.get(DeviceId::new(2)).and_then(Device::place),
            Some(RoomPoint::new(400, 386))
        );
        assert_eq!(
            list.set_place(DeviceId::new(9), RoomPoint::new(1, 1)),
            Err(ProtoError::UnknownDevice(DeviceId::new(9)))
        );
    }
}
