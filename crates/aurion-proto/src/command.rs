//! Every change a client can ask of the device model, as data, and why one is refused.
//!
//! The UI sends these today to its own model; a service and an assistant will send the same
//! values over IPC later. A command changes state only: what is selected or shown is the
//! client's own business.

use aurion_core::{
    Brightness, DeviceId, EffectKind, EffectParams, LedCount, Lighting, ParamError, ParamId,
    ParamValue, RoomPoint, RunAcross,
};

use crate::{Device, DeviceList, ProtoError, Status};

/// Which devices a lighting command changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// Every device that is ready to light; devices that are not are left alone.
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
    /// Sets one parameter of the effect.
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
    /// Gives every device that is ready to light the whole lighting of one device.
    ApplyToAll {
        /// The device whose lighting is copied.
        from: DeviceId,
    },
}

/// Why a command was refused; a refused command changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// No device has this id.
    #[error("no device has id {0:?}")]
    UnknownDevice(DeviceId),
    /// Aurion sees the device but cannot drive its light.
    #[error("device {0:?} cannot be driven")]
    NotDrivable(DeviceId),
    /// The device lights only once the user has entered its strips' LED counts.
    #[error("device {0:?} needs its LED counts first")]
    CountsNotSet(DeviceId),
    /// A parameter value of the wrong type for the parameter.
    #[error(transparent)]
    Param(#[from] ParamError),
    /// A strip count above what its header drives.
    #[error("{count:?} LEDs is more than the header's {max:?}")]
    TooManyLeds {
        /// The count asked for.
        count: LedCount,
        /// The most the header drives.
        max: LedCount,
    },
    /// A number of strip counts other than the device's number of strip zones.
    #[error("expected {expected} strip counts, got {got}")]
    StripCountMismatch {
        /// The device's strip zones.
        expected: usize,
        /// The counts given.
        got: usize,
    },
}

/// Maps a refusal of the list to the command's. A duplicate id only arises when a list is built,
/// never from a change to one device, so it is reported as the id the command could not use.
impl From<ProtoError> for CommandError {
    fn from(error: ProtoError) -> Self {
        match error {
            ProtoError::UnknownDevice(id) | ProtoError::DuplicateDevice(id) => {
                Self::UnknownDevice(id)
            }
            ProtoError::TooManyLeds { count, max } => Self::TooManyLeds { count, max },
            ProtoError::StripCountMismatch { expected, got } => {
                Self::StripCountMismatch { expected, got }
            }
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

impl DeviceList {
    /// Changes the lighting of `target` with `edit`, after checking the target can take it.
    ///
    /// # Errors
    ///
    /// [`CommandError::UnknownDevice`], [`CommandError::NotDrivable`] or
    /// [`CommandError::CountsNotSet`] when the one device targeted cannot take it.
    fn edit(&mut self, target: Target, edit: impl Fn(&mut Lighting)) -> Result<(), CommandError> {
        if let Target::Device(id) = target {
            ready(self.get(id).ok_or(CommandError::UnknownDevice(id))?)?;
        }
        for mut device in self.devices_mut() {
            let chosen = match target {
                Target::AllDevices => device.ready_lighting().is_some(),
                Target::Device(id) => device.id() == id,
            };
            if let Some(lighting) = device.lighting_mut().filter(|_| chosen) {
                edit(lighting);
            }
        }
        Ok(())
    }

    /// Applies `command`, or changes nothing and says why not.
    ///
    /// # Errors
    ///
    /// [`CommandError::UnknownDevice`] for an id the list does not have,
    /// [`CommandError::NotDrivable`] and [`CommandError::CountsNotSet`] for a lighting command on
    /// one device that cannot light yet, [`CommandError::Param`] for a value of the wrong type,
    /// and [`CommandError::TooManyLeds`] or [`CommandError::StripCountMismatch`] for strip
    /// counts the device cannot take.
    pub fn apply(&mut self, command: &Command) -> Result<(), CommandError> {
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
                self.edit(*target, |lighting| {
                    lighting.params = lighting
                        .params
                        .with(*param, *value)
                        .unwrap_or(lighting.params);
                })
            }
            Command::SetBrightness { target, brightness } => {
                self.edit(*target, |lighting| lighting.brightness = *brightness)
            }
            Command::SetRunAcross { target, run } => {
                self.edit(*target, |lighting| lighting.run = *run)
            }
            Command::SetStripCounts { device, counts } => {
                let found = self
                    .get(*device)
                    .ok_or(CommandError::UnknownDevice(*device))?;
                match found.status() {
                    Status::Unsupported => return Err(CommandError::NotDrivable(*device)),
                    Status::Ready | Status::NeedsSetup => {}
                }
                Ok(self.set_strip_counts(*device, counts)?)
            }
            Command::SetLayoutPosition { device, at } => Ok(self.set_place(*device, *at)?),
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

    /// Returns a solid lighting in `colour`.
    fn solid(colour: Rgb8) -> Lighting {
        Lighting {
            params: EffectParams {
                colour,
                ..EffectParams::BASE
            },
            ..Lighting::of(EffectKind::Solid)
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
                Control::Driven(solid(Rgb8::new(250, 10, 20))),
            ),
            strip(
                OTHER,
                Some(6),
                Control::Driven(solid(Rgb8::new(10, 240, 30))),
            ),
            strip(UNSET, None, Control::Driven(solid(Rgb8::new(5, 15, 230)))),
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
        assert_eq!(lighting(&list, OTHER).effect, EffectKind::Solid);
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

    /// Checks a move: from its free place at the top-left column to 120, 40, and past the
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
            Some(RoomPoint::new(0, 80))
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
            Err(CommandError::TooManyLeds {
                count: LedCount::clamped(21),
                max: LedCount::clamped(20)
            })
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
            Err(CommandError::StripCountMismatch {
                expected: 1,
                got: 2
            })
        );
        assert_eq!(list, before);
    }
}
