//! Every change a client can ask of the device model, as data, why one is refused, and what
//! one changed.
//!
//! The UI sends these today to its own model; a service and an assistant will send the same
//! values over IPC later. A command changes state only: what is selected or shown is the
//! client's own business. A command either changes everything it asks for or, refused,
//! nothing; taken, it returns what each device held before, so a client can tell what changed.

use aurion_core::{
    Brightness, DeviceId, EffectKind, EffectParams, LedCount, Lighting, ParamError, ParamId,
    ParamValue, RoomPoint, RunAcross, StripLength, Topology,
};

use crate::{Device, DeviceList, ProtoError, Status};

/// Which devices a lighting command changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// Every device that is ready to light, at least one; devices that are not are left alone.
    AllDevices,
    /// One device, which must be ready to light.
    Device(DeviceId),
}

/// One change to the device model.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    /// Switches the effect, keeping the parameters both effects take.
    SetEffect {
        /// The devices.
        target: Target,
        /// The new effect.
        effect: EffectKind,
    },
    /// Sets one parameter of the effect, on the devices whose effect takes it.
    SetParam {
        /// The devices.
        target: Target,
        /// The parameter.
        param: ParamId,
        /// Its new value, of the type the parameter takes.
        value: ParamValue,
    },
    /// Sets how bright the LEDs are.
    SetBrightness {
        /// The devices.
        target: Target,
        /// The new brightness.
        brightness: Brightness,
    },
    /// Runs the effect along each device or across the whole layout.
    SetRunAcross {
        /// The devices.
        target: Target,
        /// What the effect runs along.
        run: RunAcross,
    },
    /// Sets the whole lighting at once: effect, parameters, brightness and what it runs across.
    SetLighting {
        /// The devices.
        target: Target,
        /// The lighting.
        lighting: Lighting,
    },
    /// Gives every one of a device's strips its LED count, in zone order.
    SetStripCounts {
        /// The device.
        device: DeviceId,
        /// One count per strip zone.
        counts: Vec<LedCount>,
    },
    /// Moves a device in the layout space; the model keeps its box inside the space.
    SetLayoutPosition {
        /// The device.
        device: DeviceId,
        /// Where its box's top-left corner goes.
        at: RoomPoint,
    },
    /// Places every device afresh, as a list given no places does.
    ResetLayout,
    /// Gives every device that is ready to light the whole lighting of one device.
    ApplyToAll {
        /// The device whose lighting is copied.
        from: DeviceId,
    },
}

/// What a device held before a command changed it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Was {
    /// Its lighting.
    Lighting(Lighting),
    /// Its place in the layout.
    Place(RoomPoint),
    /// The length of each of its strips, in zone order.
    Strips(Vec<StripLength>),
}

/// One device a command changed, and what it held before.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Change {
    /// The device.
    pub device: DeviceId,
    /// What it held before.
    pub was: Was,
}

/// Why a command was refused; a refused command changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// No device has this id.
    #[error("no device has id {}", .0.get())]
    UnknownDevice(DeviceId),
    /// Aurion sees the device but cannot drive its light.
    #[error("device {} cannot be driven", .0.get())]
    NotDrivable(DeviceId),
    /// The device lights only once the user has entered its strips' LED counts.
    #[error("device {} needs its LED counts first", .0.get())]
    CountsNotSet(DeviceId),
    /// A command for every ready device while no device is ready to light.
    #[error("no device is ready to light")]
    NothingReady,
    /// A parameter the device's effect does not take, so setting it would change nothing.
    #[error("{effect:?} on device {} takes no {param:?}", device.get())]
    ParamNotTaken {
        /// The device.
        device: DeviceId,
        /// Its effect.
        effect: EffectKind,
        /// The parameter.
        param: ParamId,
    },
    /// A parameter value of the wrong type for the parameter.
    #[error(transparent)]
    Param(#[from] ParamError),
    /// The device model's own refusal, such as a strip count above what its header drives.
    #[error(transparent)]
    Model(ProtoError),
}

/// Maps a refusal of the list to the command's, each cause kept: an unknown device is the
/// command's own, the rest the model's.
impl From<ProtoError> for CommandError {
    fn from(error: ProtoError) -> Self {
        match error {
            ProtoError::UnknownDevice(id) => Self::UnknownDevice(id),
            ProtoError::DuplicateDevice(_)
            | ProtoError::TooManyLeds { .. }
            | ProtoError::StripCountMismatch { .. }
            | ProtoError::TooManyDevices { .. }
            | ProtoError::TooManyZones { .. } => Self::Model(error),
        }
    }
}

/// Returns the lighting of `device` for a command on it alone, or why it has none to change.
///
/// # Errors
///
/// [`CommandError::CountsNotSet`] while a strip has no count, and
/// [`CommandError::NotDrivable`] for a device Aurion cannot drive.
fn ready(device: &Device) -> Result<Lighting, CommandError> {
    match (device.status(), device.lighting()) {
        (Status::Ready, Some(lighting)) => Ok(lighting),
        (Status::NeedsSetup, _) => Err(CommandError::CountsNotSet(device.id())),
        (Status::Unsupported | Status::Ready, _) => Err(CommandError::NotDrivable(device.id())),
    }
}

/// Returns the length of each strip of `device`, in zone order.
fn strips(device: &Device) -> Vec<StripLength> {
    device
        .zones()
        .iter()
        .filter_map(|zone| match zone.topology() {
            Topology::Strip(length) => Some(length),
            Topology::Fans { .. } | Topology::Single => None,
        })
        .collect()
}

impl DeviceList {
    /// Returns the lighting of each device `target` names, after checking it can take a
    /// lighting command.
    ///
    /// # Errors
    ///
    /// [`CommandError::UnknownDevice`], [`CommandError::NotDrivable`] or
    /// [`CommandError::CountsNotSet`] when the one device targeted cannot take it, and
    /// [`CommandError::NothingReady`] for every device while none is ready.
    fn targeted(&self, target: Target) -> Result<Vec<(DeviceId, Lighting)>, CommandError> {
        match target {
            Target::Device(id) => {
                let lighting = ready(self.get(id).ok_or(CommandError::UnknownDevice(id))?)?;
                Ok(vec![(id, lighting)])
            }
            Target::AllDevices => {
                let all: Vec<(DeviceId, Lighting)> = self
                    .devices()
                    .iter()
                    .filter_map(|device| Some((device.id(), device.ready_lighting()?)))
                    .collect();
                if all.is_empty() {
                    return Err(CommandError::NothingReady);
                }
                Ok(all)
            }
        }
    }

    /// Changes the lighting of `target` with `edit`, after checking the target can take it,
    /// and returns each device whose lighting changed with what it was.
    ///
    /// # Errors
    ///
    /// The refusals of [`DeviceList::targeted`].
    fn edit(
        &mut self,
        target: Target,
        edit: impl Fn(&mut Lighting),
    ) -> Result<Vec<Change>, CommandError> {
        let chosen = self.targeted(target)?;
        let mut changes = Vec::with_capacity(chosen.len());
        for (id, was) in chosen {
            let mut lighting = was;
            edit(&mut lighting);
            if lighting == was {
                continue;
            }
            if let Some(slot) = self
                .get_mut(id)
                .as_mut()
                .and_then(|device| device.lighting_mut())
            {
                *slot = lighting;
                changes.push(Change {
                    device: id,
                    was: Was::Lighting(was),
                });
            }
        }
        Ok(changes)
    }

    /// Checks that some device `target` names runs an effect that takes `param`.
    ///
    /// # Errors
    ///
    /// The refusals of [`DeviceList::targeted`], and [`CommandError::ParamNotTaken`] naming the
    /// first device targeted when none of their effects takes it.
    fn takes(&self, target: Target, param: ParamId) -> Result<(), CommandError> {
        let chosen = self.targeted(target)?;
        if chosen
            .iter()
            .any(|(_, lighting)| lighting.effect.uses(param))
        {
            return Ok(());
        }
        let (device, effect) = chosen
            .first()
            .map(|(id, lighting)| (*id, lighting.effect))
            .ok_or(CommandError::NothingReady)?;
        Err(CommandError::ParamNotTaken {
            device,
            effect,
            param,
        })
    }

    /// Gives device `device` the strip `counts`, returning its strips' lengths before.
    ///
    /// # Errors
    ///
    /// [`CommandError::UnknownDevice`], [`CommandError::NotDrivable`] for a device Aurion
    /// cannot drive, and the refusals of [`DeviceList::set_strip_counts`].
    fn count(
        &mut self,
        device: DeviceId,
        counts: &[LedCount],
    ) -> Result<Vec<Change>, CommandError> {
        let found = self
            .get(device)
            .ok_or(CommandError::UnknownDevice(device))?;
        match found.status() {
            Status::Unsupported => return Err(CommandError::NotDrivable(device)),
            Status::Ready | Status::NeedsSetup => {}
        }
        let was = strips(found);
        self.set_strip_counts(device, counts)?;
        let now = self.get(device).map(strips);
        Ok((now.as_ref() != Some(&was))
            .then_some(Change {
                device,
                was: Was::Strips(was),
            })
            .into_iter()
            .collect())
    }

    /// Applies `command`, or changes nothing and says why not.
    ///
    /// Returns each device the command changed, with what it held before; none when the model
    /// already held what was asked.
    ///
    /// # Errors
    ///
    /// [`CommandError::UnknownDevice`] for an id the list does not have,
    /// [`CommandError::NotDrivable`] and [`CommandError::CountsNotSet`] for a lighting command on
    /// one device that cannot light yet, [`CommandError::NothingReady`] for one on every
    /// device while none can, [`CommandError::Param`] for a value of the wrong type,
    /// [`CommandError::ParamNotTaken`] for a parameter no targeted effect takes, and
    /// [`CommandError::Model`] for strip counts the
    /// device cannot take.
    pub fn apply(&mut self, command: &Command) -> Result<Vec<Change>, CommandError> {
        match command {
            Command::SetEffect { target, effect } => self.edit(*target, |lighting| {
                lighting.params = lighting.params.switched(lighting.effect, *effect);
                lighting.effect = *effect;
            }),
            Command::SetParam {
                target,
                param,
                value,
            } => {
                EffectParams::BASE.with(*param, *value)?;
                self.takes(*target, *param)?;
                self.edit(*target, |lighting| {
                    if lighting.effect.uses(*param) {
                        lighting.params = lighting
                            .params
                            .with(*param, *value)
                            .unwrap_or(lighting.params);
                    }
                })
            }
            Command::SetBrightness { target, brightness } => {
                self.edit(*target, |lighting| lighting.brightness = *brightness)
            }
            Command::SetRunAcross { target, run } => {
                self.edit(*target, |lighting| lighting.run = *run)
            }
            Command::SetLighting { target, lighting } => {
                self.edit(*target, |each| *each = *lighting)
            }
            Command::SetStripCounts { device, counts } => self.count(*device, counts),
            Command::SetLayoutPosition { device, at } => {
                let was = self
                    .get(*device)
                    .ok_or(CommandError::UnknownDevice(*device))?
                    .place();
                self.set_place(*device, *at)?;
                let now = self.get(*device).and_then(Device::place);
                Ok(was
                    .filter(|was| now != Some(*was))
                    .map(|was| Change {
                        device: *device,
                        was: Was::Place(was),
                    })
                    .into_iter()
                    .collect())
            }
            Command::ResetLayout => {
                let before = self.reset_places();
                Ok(before
                    .into_iter()
                    .filter(|(id, was)| self.get(*id).and_then(Device::place) != Some(*was))
                    .map(|(device, was)| Change {
                        device,
                        was: Was::Place(was),
                    })
                    .collect())
            }
            Command::ApplyToAll { from } => {
                let lighting = ready(self.get(*from).ok_or(CommandError::UnknownDevice(*from))?)?;
                self.edit(Target::AllDevices, |each| *each = lighting)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use aurion_core::{Direction, Rgb8, Speed, StripLength, Topology};

    use super::*;
    use crate::{Control, DeviceKind, Zone};

    /// The ready strip device.
    const STRIP: DeviceId = DeviceId::new(1);
    /// The second ready strip device.
    const OTHER: DeviceId = DeviceId::new(2);
    /// The device whose strip has no count yet.
    const UNSET: DeviceId = DeviceId::new(3);
    /// The device Aurion cannot drive.
    const CARD: DeviceId = DeviceId::new(4);
    /// A device id the list does not have.
    const MISSING: DeviceId = DeviceId::new(9);

    /// Returns a wave lighting in `colour`: an effect that takes a colour, a speed and a direction.
    fn wave(colour: Rgb8) -> Lighting {
        Lighting {
            params: EffectParams {
                colour,
                ..EffectParams::BASE
            },
            ..Lighting::of(EffectKind::Wave)
        }
    }

    /// Returns a device `id` with one strip on a 20-LED header holding `count` LEDs, or unset.
    ///
    /// # Panics
    ///
    /// When `count` is above 20.
    fn strip(id: DeviceId, count: Option<u16>, control: Control) -> Device {
        let unset = StripLength::unset(LedCount::clamped(20));
        let length = count.map_or(unset, |count| {
            unset.with_count(LedCount::clamped(count)).unwrap()
        });
        Device::new(
            id,
            "S".to_owned(),
            "T".to_owned(),
            DeviceKind::Motherboard,
            control,
        )
        .with_zone(Zone::new("H".to_owned(), Topology::Strip(length)))
    }

    /// Returns the list: two ready strips lit red and green, one strip with no count lit
    /// blue, and a card Aurion cannot drive.
    ///
    /// # Panics
    ///
    /// Never: the ids differ.
    fn list() -> DeviceList {
        DeviceList::new(vec![
            strip(
                STRIP,
                Some(4),
                Control::Driven(wave(Rgb8::new(250, 10, 20))),
            ),
            strip(
                OTHER,
                Some(6),
                Control::Driven(wave(Rgb8::new(10, 240, 30))),
            ),
            strip(UNSET, None, Control::Driven(wave(Rgb8::new(5, 15, 230)))),
            strip(CARD, Some(1), Control::Unsupported),
        ])
        .unwrap()
    }

    /// Returns the lighting of device `id` in `list`.
    ///
    /// # Panics
    ///
    /// When the device is missing or not driven.
    fn lighting(list: &DeviceList, id: DeviceId) -> Lighting {
        list.get(id).and_then(Device::lighting).unwrap()
    }

    /// Checks a new effect on one device: it switches, keeps its colour, takes the new
    /// effect's own defaults, and leaves the other device alone.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn set_effect_switches_one_device() {
        let mut list = list();
        let target = Target::Device(STRIP);
        list.apply(&Command::SetEffect {
            target,
            effect: EffectKind::Chase,
        })
        .unwrap();
        let after = lighting(&list, STRIP);
        assert_eq!(after.effect, EffectKind::Chase);
        assert_eq!(after.params.colour, Rgb8::new(250, 10, 20));
        assert_eq!(after.params.colour2, Rgb8::BLACK);
        assert_eq!(lighting(&list, OTHER).effect, EffectKind::Wave);
    }

    /// Checks a parameter on every device: both ready devices take the speed, and the one
    /// that needs its counts does not.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn set_param_reaches_every_ready_device() {
        let mut list = list();
        let speed = ParamValue::Speed(Speed::new(9).unwrap());
        list.apply(&Command::SetParam {
            target: Target::AllDevices,
            param: ParamId::Speed,
            value: speed,
        })
        .unwrap();
        assert_eq!(lighting(&list, STRIP).params.speed, Speed::new(9).unwrap());
        assert_eq!(lighting(&list, OTHER).params.speed, Speed::new(9).unwrap());
        assert_eq!(lighting(&list, UNSET).params.speed, Speed::MIDDLE);
    }

    /// Checks brightness on one device: 40 there, full on the other.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn set_brightness_on_one_device() {
        let mut list = list();
        list.apply(&Command::SetBrightness {
            target: Target::Device(OTHER),
            brightness: Brightness::new(40).unwrap(),
        })
        .unwrap();
        assert_eq!(lighting(&list, OTHER).brightness.percent(), 40);
        assert_eq!(lighting(&list, STRIP).brightness.percent(), 100);
    }

    /// Checks the run setting on one device: whole layout there, each device on the other.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn set_run_across_on_one_device() {
        let mut list = list();
        list.apply(&Command::SetRunAcross {
            target: Target::Device(STRIP),
            run: RunAcross::WholeLayout,
        })
        .unwrap();
        assert_eq!(lighting(&list, STRIP).run, RunAcross::WholeLayout);
        assert_eq!(lighting(&list, OTHER).run, RunAcross::EachDevice);
    }

    /// Checks strip counts: the unset strip takes 12 LEDs and the device becomes ready.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn set_strip_counts_makes_a_device_ready() {
        let mut list = list();
        list.apply(&Command::SetStripCounts {
            device: UNSET,
            counts: vec![LedCount::clamped(12)],
        })
        .unwrap();
        let device = list.get(UNSET).unwrap();
        assert_eq!(device.led_count(), Some(12));
        assert_eq!(device.status(), Status::Ready);
    }

    /// Checks a move: from its spread place to 120, 40, and past the
    /// bottom-right edge to the last place its 160 by 14 box fits.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn set_layout_position_moves_and_clamps() {
        let mut list = list();
        assert_eq!(
            list.get(OTHER).and_then(Device::place),
            Some(RoomPoint::new(340, 93))
        );
        list.apply(&Command::SetLayoutPosition {
            device: OTHER,
            at: RoomPoint::new(120, 40),
        })
        .unwrap();
        assert_eq!(
            list.get(OTHER).and_then(Device::place),
            Some(RoomPoint::new(120, 40))
        );
        list.apply(&Command::SetLayoutPosition {
            device: OTHER,
            at: RoomPoint::new(10_000, 10_000),
        })
        .unwrap();
        assert_eq!(
            list.get(OTHER).and_then(Device::place),
            Some(RoomPoint::new(400, 386))
        );
    }

    /// Checks apply to all: the other ready device takes the first one's whole lighting, and
    /// the one that needs its counts keeps its own.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn apply_to_all_copies_one_lighting() {
        let mut list = list();
        list.apply(&Command::SetParam {
            target: Target::Device(STRIP),
            param: ParamId::Direction,
            value: ParamValue::Direction(Direction::Backward),
        })
        .unwrap();
        list.apply(&Command::ApplyToAll { from: STRIP }).unwrap();
        assert_eq!(lighting(&list, OTHER), lighting(&list, STRIP));
        assert_eq!(lighting(&list, OTHER).params.direction, Direction::Backward);
        assert_eq!(lighting(&list, UNSET).params.colour, Rgb8::new(5, 15, 230));
    }

    /// Checks that a command naming a device the list lacks is refused and changes nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn an_unknown_device_is_refused() {
        let mut list = list();
        let before = list.clone();
        let refused = list.apply(&Command::SetEffect {
            target: Target::Device(MISSING),
            effect: EffectKind::Wave,
        });
        assert_eq!(refused, Err(CommandError::UnknownDevice(MISSING)));
        let moved = list.apply(&Command::SetLayoutPosition {
            device: MISSING,
            at: RoomPoint::new(1, 1),
        });
        assert_eq!(moved, Err(CommandError::UnknownDevice(MISSING)));
        assert_eq!(list, before);
    }

    /// Checks that lighting a device Aurion cannot drive is refused, as is giving it counts.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_device_that_cannot_be_driven_is_refused() {
        let mut list = list();
        let before = list.clone();
        let refused = list.apply(&Command::SetBrightness {
            target: Target::Device(CARD),
            brightness: Brightness::FULL,
        });
        assert_eq!(refused, Err(CommandError::NotDrivable(CARD)));
        let counts = list.apply(&Command::SetStripCounts {
            device: CARD,
            counts: vec![LedCount::clamped(1)],
        });
        assert_eq!(counts, Err(CommandError::NotDrivable(CARD)));
        assert_eq!(list, before);
    }

    /// Checks that lighting a device whose counts are not set is refused, and copying from it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_device_without_counts_is_refused() {
        let mut list = list();
        let before = list.clone();
        let refused = list.apply(&Command::SetRunAcross {
            target: Target::Device(UNSET),
            run: RunAcross::WholeLayout,
        });
        assert_eq!(refused, Err(CommandError::CountsNotSet(UNSET)));
        let copied = list.apply(&Command::ApplyToAll { from: UNSET });
        assert_eq!(copied, Err(CommandError::CountsNotSet(UNSET)));
        assert_eq!(list, before);
    }

    /// Checks that a parameter value of the wrong type is refused and changes nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_value_of_the_wrong_kind_is_refused() {
        let mut list = list();
        let before = list.clone();
        let colour = ParamValue::Colour(Rgb8::new(1, 2, 3));
        let refused = list.apply(&Command::SetParam {
            target: Target::AllDevices,
            param: ParamId::Speed,
            value: colour,
        });
        assert_eq!(
            refused,
            Err(CommandError::Param(ParamError::WrongKind {
                param: ParamId::Speed,
                value: colour
            }))
        );
        assert_eq!(list, before);
    }

    /// Checks that a strip count above its header's maximum is refused and changes nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_count_out_of_range_is_refused() {
        let mut list = list();
        let before = list.clone();
        let refused = list.apply(&Command::SetStripCounts {
            device: UNSET,
            counts: vec![LedCount::clamped(21)],
        });
        assert_eq!(
            refused,
            Err(CommandError::Model(ProtoError::TooManyLeds {
                device: UNSET,
                zone: 0,
                count: LedCount::clamped(21),
                max: LedCount::clamped(20)
            }))
        );
        assert_eq!(list, before);
    }

    /// Checks that the wrong number of strip counts is refused and changes nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_wrong_number_of_counts_is_refused() {
        let mut list = list();
        let before = list.clone();
        let refused = list.apply(&Command::SetStripCounts {
            device: UNSET,
            counts: vec![LedCount::clamped(2), LedCount::clamped(3)],
        });
        assert_eq!(
            refused,
            Err(CommandError::Model(ProtoError::StripCountMismatch {
                expected: 1,
                got: 2
            }))
        );
        assert_eq!(list, before);
    }

    /// Checks a whole lighting on one device: it takes every part, the record holds what it
    /// was, and setting it again changes nothing and records nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn set_lighting_records_what_it_replaced() {
        let mut list = list();
        let before = lighting(&list, OTHER);
        let rainbow = Lighting {
            brightness: Brightness::new(30).unwrap(),
            run: RunAcross::WholeLayout,
            ..Lighting::of(EffectKind::Rainbow)
        };
        let command = Command::SetLighting {
            target: Target::Device(OTHER),
            lighting: rainbow,
        };
        let changes = list.apply(&command).unwrap();
        assert_eq!(
            changes,
            vec![Change {
                device: OTHER,
                was: Was::Lighting(before)
            }]
        );
        assert_eq!(lighting(&list, OTHER), rainbow);
        assert_eq!(lighting(&list, STRIP).effect, EffectKind::Wave);
        assert_eq!(list.apply(&command), Ok(Vec::new()));
    }

    /// Checks the records of a move and of strip counts: each holds the device's place or
    /// strip lengths from before.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn moves_and_counts_record_what_they_replaced() {
        let mut list = list();
        let place = list.get(OTHER).and_then(Device::place).unwrap();
        let moved = list.apply(&Command::SetLayoutPosition {
            device: OTHER,
            at: RoomPoint::new(300, 300),
        });
        assert_eq!(
            moved,
            Ok(vec![Change {
                device: OTHER,
                was: Was::Place(place)
            }])
        );
        let counted = list.apply(&Command::SetStripCounts {
            device: UNSET,
            counts: vec![LedCount::clamped(9)],
        });
        assert_eq!(
            counted,
            Ok(vec![Change {
                device: UNSET,
                was: Was::Strips(vec![StripLength::unset(LedCount::clamped(20))])
            }])
        );
    }

    /// Checks a command for every device while none is ready: refused, not taken as done.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_device_with_none_ready_is_refused() {
        let mut list = DeviceList::new(vec![
            strip(UNSET, None, Control::Driven(wave(Rgb8::new(1, 2, 3)))),
            strip(CARD, Some(1), Control::Unsupported),
        ])
        .unwrap();
        let refused = list.apply(&Command::SetBrightness {
            target: Target::AllDevices,
            brightness: Brightness::FULL,
        });
        assert_eq!(refused, Err(CommandError::NothingReady));
    }

    /// Checks a parameter no targeted effect takes: a colour for a rainbow is refused and named,
    /// on one device and on all; on all, a device whose effect takes it still gets it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_parameter_the_effect_does_not_take_is_refused() {
        let mut rainbow = list();
        for target in [Target::Device(STRIP), Target::AllDevices] {
            rainbow
                .apply(&Command::SetEffect {
                    target,
                    effect: EffectKind::Rainbow,
                })
                .unwrap();
            let before = rainbow.clone();
            let refused = rainbow.apply(&Command::SetParam {
                target,
                param: ParamId::Colour,
                value: ParamValue::Colour(Rgb8::new(1, 2, 3)),
            });
            assert_eq!(
                refused,
                Err(CommandError::ParamNotTaken {
                    device: STRIP,
                    effect: EffectKind::Rainbow,
                    param: ParamId::Colour
                })
            );
            assert_eq!(rainbow, before);
        }
        let mut mixed = list();
        mixed
            .apply(&Command::SetEffect {
                target: Target::Device(STRIP),
                effect: EffectKind::Rainbow,
            })
            .unwrap();
        let colour = ParamValue::Colour(Rgb8::new(7, 8, 9));
        let changes = mixed.apply(&Command::SetParam {
            target: Target::AllDevices,
            param: ParamId::Colour,
            value: colour,
        });
        assert_eq!(changes.map(|all| all.len()), Ok(1));
        assert_eq!(lighting(&mixed, OTHER).params.colour, Rgb8::new(7, 8, 9));
    }

    /// Checks a reset: moved devices go back to their spread places, the record holds where
    /// each moved one was, and a second reset changes nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reset_layout_spreads_the_devices_again() {
        let mut list = list();
        let fresh = list.clone();
        let at = RoomPoint::new(7, 7);
        list.apply(&Command::SetLayoutPosition { device: CARD, at })
            .unwrap();
        let changes = list.apply(&Command::ResetLayout);
        assert_eq!(
            changes,
            Ok(vec![Change {
                device: CARD,
                was: Was::Place(at)
            }])
        );
        assert_eq!(list, fresh);
        assert_eq!(list.apply(&Command::ResetLayout), Ok(Vec::new()));
    }

    /// Checks that a duplicate id keeps its own cause through a command's error, not taken for
    /// an unknown device, and that refusals print ids as numbers.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn list_refusals_keep_their_cause() {
        let duplicate = ProtoError::DuplicateDevice(STRIP);
        assert_eq!(
            CommandError::from(duplicate),
            CommandError::Model(duplicate)
        );
        assert_eq!(
            CommandError::NotDrivable(CARD).to_string(),
            "device 4 cannot be driven"
        );
    }
}
