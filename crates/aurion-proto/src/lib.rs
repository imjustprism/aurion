//! Plain data the service sends the UI: device summaries, their zones, the colour of every LED
//! and the lighting each device is asked to show.
//!
//! These types carry no behaviour beyond keeping their own invariants: a zone always holds
//! exactly one colour per LED its topology has, a strip never holds more LEDs than its header
//! can drive, and a [`DeviceList`] never holds two devices with the same [`DeviceId`].

use std::collections::HashSet;

use aurion_core::{ProductId, Rgb8, VendorId};

/// Identifies one device for as long as the service runs; unique within a [`DeviceList`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(pub u32);

/// A number of LEDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedCount(pub u16);

impl LedCount {
    /// Returns the count as a `usize`, for sizing buffers.
    #[must_use]
    pub fn get(self) -> usize {
        usize::from(self.0)
    }
}

/// A number of fans chained on one zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanCount(pub u8);

/// How many LEDs a strip on a header has, which only the user can say, and the most the header
/// can drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StripLength {
    /// The LEDs on the strip, or `None` until the user enters them; never above `max`.
    count: Option<LedCount>,
    /// The most LEDs the header can drive.
    max: LedCount,
}

impl StripLength {
    /// Returns the length of a strip on a header that drives at most `max` LEDs, before the
    /// user has said how many it has.
    #[must_use]
    pub const fn unset(max: LedCount) -> Self {
        Self { count: None, max }
    }

    /// Returns this length with `count` LEDs.
    ///
    /// # Errors
    ///
    /// [`ProtoError::TooManyLeds`] when `count` is above the header's maximum.
    pub const fn with_count(self, count: LedCount) -> Result<Self, ProtoError> {
        if count.0 > self.max.0 {
            return Err(ProtoError::TooManyLeds {
                count,
                max: self.max,
            });
        }
        Ok(Self {
            count: Some(count),
            max: self.max,
        })
    }

    /// Returns how many LEDs the strip has, or `None` while the user has not said.
    #[must_use]
    pub const fn count(self) -> Option<LedCount> {
        self.count
    }

    /// Returns the most LEDs the header can drive.
    #[must_use]
    pub const fn max(self) -> LedCount {
        self.max
    }
}

/// How a zone's LEDs sit in space, which decides how a preview draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Topology {
    /// Fans chained one after another, each with an inner and an outer ring.
    ///
    /// LEDs run fan by fan; within a fan the inner ring comes first, then the outer ring,
    /// each ring in its own clockwise order.
    Fans {
        /// Fans on the zone.
        fans: FanCount,
        /// LEDs on each fan's inner ring.
        inner: LedCount,
        /// LEDs on each fan's outer ring.
        outer: LedCount,
    },
    /// A straight run of LEDs on a header, first LED first.
    Strip(StripLength),
    /// One area the device lights as a whole, held as a single LED.
    Single,
}

impl Topology {
    /// Returns how many LEDs the topology has, or `None` for a strip whose length is not set.
    #[must_use]
    pub fn led_count(self) -> Option<usize> {
        match self {
            Self::Fans { fans, inner, outer } => {
                Some(usize::from(fans.0).saturating_mul(inner.get().saturating_add(outer.get())))
            }
            Self::Strip(length) => length.count().map(LedCount::get),
            Self::Single => Some(1),
        }
    }
}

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    /// A hub that drives chained fans.
    FanHub,
    /// A motherboard's own lighting and ARGB headers.
    Motherboard,
    /// A graphics card.
    Graphics,
}

/// A lighting effect a device can be asked to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    /// One colour, held.
    Static,
    /// One colour fading in and out.
    Breathing,
    /// Every hue, turning around each fan and along each strip.
    Rainbow,
    /// One colour with a bright band travelling along the LEDs.
    Wave,
}

impl Effect {
    /// Every effect, in the order a picker lists them; a test checks it holds each variant once.
    pub const ALL: [Self; 4] = [Self::Static, Self::Breathing, Self::Rainbow, Self::Wave];

    /// Returns the effect's name as the user sees it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Static => "Solid",
            Self::Breathing => "Breathing",
            Self::Rainbow => "Rainbow",
            Self::Wave => "Wave",
        }
    }

    /// Returns whether the effect uses the chosen colour.
    #[must_use]
    pub const fn uses_colour(self) -> bool {
        match self {
            Self::Static | Self::Breathing | Self::Wave => true,
            Self::Rainbow => false,
        }
    }

    /// Returns whether the LEDs change over time under this effect.
    #[must_use]
    pub const fn animates(self) -> bool {
        match self {
            Self::Static => false,
            Self::Breathing | Self::Rainbow | Self::Wave => true,
        }
    }
}

/// A brightness as a whole percentage, `0..=100`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Brightness(u8);

impl Brightness {
    /// Full brightness.
    pub const FULL: Self = Self(100);

    /// Returns the brightness `percent`, or `None` when it is above 100.
    #[must_use]
    pub const fn new(percent: u8) -> Option<Self> {
        if percent <= 100 {
            Some(Self(percent))
        } else {
            None
        }
    }

    /// Returns the brightness as a percentage, `0..=100`.
    #[must_use]
    pub const fn percent(self) -> u8 {
        self.0
    }
}

/// The lighting a device is asked to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lighting {
    /// The effect.
    pub effect: Effect,
    /// The colour for effects that use one ([`Effect::uses_colour`]).
    pub colour: Rgb8,
    /// How bright the LEDs are, applied after the effect.
    pub brightness: Brightness,
}

/// Whether Aurion can change a device's light.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    /// Aurion drives the device, asking it to show this lighting.
    Driven(Lighting),
    /// Aurion sees the device but cannot change its light yet; its LED colours are not known.
    Unsupported,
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
        }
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

    /// Returns the device's zones in order, for writing their LED colours.
    pub fn zones_mut(&mut self) -> impl Iterator<Item = &mut Zone> {
        self.zones.iter_mut()
    }

    /// Returns the lighting the device is asked to show, or `None` when Aurion cannot drive it.
    #[must_use]
    pub const fn lighting(&self) -> Option<Lighting> {
        match self.control {
            Control::Driven(lighting) => Some(lighting),
            Control::Unsupported => None,
        }
    }

    /// Returns the device's lighting for writing, or `None` when Aurion cannot drive it.
    pub const fn lighting_mut(&mut self) -> Option<&mut Lighting> {
        match &mut self.control {
            Control::Driven(lighting) => Some(lighting),
            Control::Unsupported => None,
        }
    }

    /// Returns what the device needs before it lights as asked.
    #[must_use]
    pub fn status(&self) -> Status {
        match self.control {
            Control::Unsupported => Status::Unsupported,
            Control::Driven(_) if self.led_count().is_none() => Status::NeedsSetup,
            Control::Driven(_) => Status::Ready,
        }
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
    pub fn set_strip_counts(&mut self, counts: &[LedCount]) -> Result<(), ProtoError> {
        let strips = self
            .zones
            .iter()
            .filter(|zone| matches!(zone.topology, Topology::Strip(_)))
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
            .filter_map(|zone| match zone.topology {
                Topology::Strip(length) => Some(length),
                Topology::Fans { .. } | Topology::Single => None,
            })
            .zip(counts)
            .map(|(length, count)| length.with_count(*count))
            .collect::<Result<Vec<_>, _>>()?;
        let strip_zones = self
            .zones
            .iter_mut()
            .filter(|zone| matches!(zone.topology, Topology::Strip(_)));
        for (zone, length) in strip_zones.zip(lengths) {
            zone.topology = Topology::Strip(length);
            zone.leds = vec![Rgb8::BLACK; length.count().map_or(0, LedCount::get)];
        }
        Ok(())
    }
}

/// Why device data could not be built or changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProtoError {
    /// Two devices share one id.
    #[error("device id {0:?} appears more than once")]
    DuplicateDevice(DeviceId),
    /// A strip was given more LEDs than its header can drive.
    #[error("{count:?} LEDs is more than the header's {max:?}")]
    TooManyLeds {
        /// The count asked for.
        count: LedCount,
        /// The most the header can drive.
        max: LedCount,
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

/// Every device the service knows about, each id once.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DeviceList {
    /// The devices in the order the service lists them.
    devices: Vec<Device>,
}

impl DeviceList {
    /// Returns the list of `devices`.
    ///
    /// # Errors
    ///
    /// [`ProtoError::DuplicateDevice`] when two devices share an id.
    pub fn new(devices: Vec<Device>) -> Result<Self, ProtoError> {
        let mut seen = HashSet::with_capacity(devices.len());
        if let Some(device) = devices.iter().find(|device| !seen.insert(device.id)) {
            return Err(ProtoError::DuplicateDevice(device.id));
        }
        Ok(Self { devices })
    }

    /// Returns the devices in order.
    #[must_use]
    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    /// Returns the devices in order, for updating their lighting or LED colours.
    pub fn devices_mut(&mut self) -> impl Iterator<Item = &mut Device> {
        self.devices.iter_mut()
    }

    /// Returns the device with id `id`, if the list has it.
    #[must_use]
    pub fn get(&self, id: DeviceId) -> Option<&Device> {
        self.devices.iter().find(|device| device.id == id)
    }

    /// Returns the device with id `id` for writing, if the list has it.
    pub fn get_mut(&mut self, id: DeviceId) -> Option<&mut Device> {
        self.devices.iter_mut().find(|device| device.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lighting the test devices are driven with.
    const LIGHTING: Lighting = Lighting {
        effect: Effect::Static,
        colour: Rgb8::new(200, 100, 40),
        brightness: Brightness::FULL,
    };

    /// Returns a driven device with id `id` and no zones.
    fn bare(id: u32) -> Device {
        Device::new(
            DeviceId(id),
            "Board".to_owned(),
            "Test".to_owned(),
            DeviceKind::Motherboard,
            Control::Driven(LIGHTING),
        )
    }

    /// Returns a driven device with id `id` and one strip of `leds` LEDs on a 1024 header.
    ///
    /// # Panics
    ///
    /// When `leds` is above 1024.
    fn device(id: u32, leds: u16) -> Device {
        let length = StripLength::unset(LedCount(1024))
            .with_count(LedCount(leds))
            .unwrap();
        bare(id).with_zone(Zone::new("Header".to_owned(), Topology::Strip(length)))
    }

    /// Returns a device with two unset strips on headers of at most 10 and 20 LEDs, then a
    /// single zone.
    fn unset_board() -> Device {
        bare(4)
            .with_zone(Zone::new(
                "Header 1".to_owned(),
                Topology::Strip(StripLength::unset(LedCount(10))),
            ))
            .with_zone(Zone::new(
                "Header 2".to_owned(),
                Topology::Strip(StripLength::unset(LedCount(20))),
            ))
            .with_zone(Zone::new("Logo".to_owned(), Topology::Single))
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
                fans: FanCount(3),
                inner: LedCount(8),
                outer: LedCount(12),
            },
        );
        assert_eq!(zone.leds().len(), 60);
        assert_eq!(Topology::Single.led_count(), Some(1));
    }

    /// Checks that a strip whose length is not set has no LEDs and no count, and a set one
    /// has its count.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn unset_strip_has_no_count() {
        let unset = StripLength::unset(LedCount(1024));
        assert_eq!(Topology::Strip(unset).led_count(), None);
        assert_eq!(
            Zone::new("H".to_owned(), Topology::Strip(unset)).leds(),
            &[]
        );
        let set = unset.with_count(LedCount(27)).unwrap();
        assert_eq!(Topology::Strip(set).led_count(), Some(27));
        let zero = unset.with_count(LedCount(0)).unwrap();
        assert_eq!(zero.count(), Some(LedCount(0)));
    }

    /// Checks that a strip takes its header's maximum and refuses one LED more.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn strip_stops_at_its_header_maximum() {
        let unset = StripLength::unset(LedCount(1024));
        assert_eq!(
            unset.with_count(LedCount(1024)).map(StripLength::count),
            Ok(Some(LedCount(1024)))
        );
        assert_eq!(
            unset.with_count(LedCount(1025)),
            Err(ProtoError::TooManyLeds {
                count: LedCount(1025),
                max: LedCount(1024)
            })
        );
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
        board.set_strip_counts(&[LedCount(3), LedCount(0)]).unwrap();
        assert_eq!(board.status(), Status::Ready);
        board.control = Control::Unsupported;
        assert_eq!(board.status(), Status::Unsupported);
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
            .set_strip_counts(&[LedCount(3), LedCount(17)])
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
            board.set_strip_counts(&[LedCount(3), LedCount(21)]),
            Err(ProtoError::TooManyLeds {
                count: LedCount(21),
                max: LedCount(20)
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
            board.set_strip_counts(&[LedCount(3)]),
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
        assert_eq!(error, Err(ProtoError::DuplicateDevice(DeviceId(1))));
    }

    /// Checks that a list finds a device by id and not a missing one.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn list_finds_devices_by_id() {
        let list = DeviceList::new(vec![device(7, 4), device(9, 5)]).unwrap();
        assert_eq!(list.get(DeviceId(9)).and_then(Device::led_count), Some(5));
        assert!(list.get(DeviceId(8)).is_none());
    }

    /// Checks that a brightness above 100 percent is refused and 100 is kept.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn brightness_stops_at_full() {
        assert_eq!(Brightness::new(101), None);
        assert_eq!(Brightness::new(100), Some(Brightness::FULL));
        assert_eq!(Brightness::new(0).map(Brightness::percent), Some(0));
    }

    /// Checks that [`Effect::ALL`] holds every effect exactly once, at its own position.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn all_effects_are_listed_once() {
        let position = |effect: Effect| match effect {
            Effect::Static => 0,
            Effect::Breathing => 1,
            Effect::Rainbow => 2,
            Effect::Wave => 3,
        };
        for (index, effect) in Effect::ALL.into_iter().enumerate() {
            assert_eq!(position(effect), index);
        }
    }
}
