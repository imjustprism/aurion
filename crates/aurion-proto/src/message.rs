//! The messages a client and the service exchange, one request and one reply at a time.
//!
//! A client opens with [`Request::Hello`]; the service takes nothing else first. A client that
//! wants to follow the state sends [`Request::Watch`] with the version it holds, and the service
//! answers once the state moves past it, or after a while with the state as it is.

use crate::codec::{
    get_command, get_command_error, get_list, put_command, put_command_error, put_list,
};
use crate::wire::{Reader, WireError, Writer};
use crate::{Command, CommandError, DeviceList};

/// How many changes the service's state has taken since it started; it only grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct StateVersion(pub u64);

/// What a client asks the service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Opens the conversation; the frame's version says which protocol the client speaks.
    Hello,
    /// Asks for every device and the state's version.
    ListDevices,
    /// Asks the service to apply a command to its state.
    Apply(Command),
    /// Asks for the state once its version is past `since`, or after the service's wait.
    Watch {
        /// The version the client holds.
        since: StateVersion,
    },
    /// Asks the service to look for devices again and to drive again the ones it lost.
    Rescan,
    /// Asks the service to put every device back and end.
    Stop,
}

/// Why the service would not take a request at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// A request came before [`Request::Hello`].
    #[error("the service needs a hello first")]
    HelloFirst,
    /// The request did not decode.
    #[error("the service could not read the request")]
    Malformed,
    /// The service already serves as many clients as it takes.
    #[error("the service serves as many clients as it takes")]
    Busy,
}

/// What the service answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The hello was taken.
    Welcome,
    /// Every device, at this version of the state.
    State {
        /// The state's version.
        version: StateVersion,
        /// The devices.
        devices: DeviceList,
    },
    /// The command was applied; the state is now at this version.
    Applied {
        /// The state's version after the command.
        version: StateVersion,
    },
    /// The command was refused and changed nothing.
    Refused(CommandError),
    /// The request was not taken.
    Refusal(Refusal),
    /// The service is putting every device back and ending.
    Stopping,
}

impl Request {
    /// Returns the request as a frame for [`crate::wire::write_frame`].
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut writer = match self {
            Self::Hello => Writer::new(0),
            Self::ListDevices => Writer::new(1),
            Self::Apply(command) => {
                let mut writer = Writer::new(2);
                put_command(&mut writer, command);
                writer
            }
            Self::Watch { since } => {
                let mut writer = Writer::new(3);
                writer.u64(since.0);
                writer
            }
            Self::Rescan => Writer::new(4),
            Self::Stop => Writer::new(5),
        };
        writer.u8(END);
        writer.finish()
    }

    /// Returns the request in `frame`, as [`crate::wire::read_frame`] returned it.
    ///
    /// # Errors
    ///
    /// [`WireError`] for another version, an unknown tag, a value out of its range, a body cut
    /// short or bytes after it.
    pub fn decode(frame: &[u8]) -> Result<Self, WireError> {
        let (mut reader, tag) = Reader::open(frame)?;
        let request = match tag {
            0 => Self::Hello,
            1 => Self::ListDevices,
            2 => Self::Apply(get_command(&mut reader)?),
            3 => Self::Watch {
                since: StateVersion(reader.u64()?),
            },
            4 => Self::Rescan,
            5 => Self::Stop,
            tag => {
                return Err(WireError::UnknownTag {
                    what: "request",
                    tag,
                });
            }
        };
        end(reader)?;
        Ok(request)
    }
}

/// Returns the frame of a [`Reply::State`] of `devices` at `version`, without a copy of the
/// list.
#[must_use]
pub fn state_frame(version: StateVersion, devices: &DeviceList) -> Vec<u8> {
    let mut writer = Writer::new(1);
    writer.u64(version.0);
    put_list(&mut writer, devices);
    writer.u8(END);
    writer.finish()
}

impl Reply {
    /// Returns the reply as a frame for [`crate::wire::write_frame`].
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut writer = match self {
            Self::Welcome => Writer::new(0),
            Self::State { version, devices } => return state_frame(*version, devices),
            Self::Applied { version } => {
                let mut writer = Writer::new(2);
                writer.u64(version.0);
                writer
            }
            Self::Refused(error) => {
                let mut writer = Writer::new(3);
                put_command_error(&mut writer, error);
                writer
            }
            Self::Refusal(refusal) => {
                let mut writer = Writer::new(4);
                writer.u8(match refusal {
                    Refusal::HelloFirst => 0,
                    Refusal::Malformed => 1,
                    Refusal::Busy => 2,
                });
                writer
            }
            Self::Stopping => Writer::new(5),
        };
        writer.u8(END);
        writer.finish()
    }

    /// Returns the reply in `frame`, as [`crate::wire::read_frame`] returned it.
    ///
    /// # Errors
    ///
    /// [`WireError`] for another version, an unknown tag, a value out of its range, a device
    /// list its own checks refuse, a body cut short or bytes after it.
    pub fn decode(frame: &[u8]) -> Result<Self, WireError> {
        let (mut reader, tag) = Reader::open(frame)?;
        let reply = match tag {
            0 => Self::Welcome,
            1 => Self::State {
                version: StateVersion(reader.u64()?),
                devices: get_list(&mut reader)?,
            },
            2 => Self::Applied {
                version: StateVersion(reader.u64()?),
            },
            3 => Self::Refused(get_command_error(&mut reader)?),
            4 => Self::Refusal(match reader.u8()? {
                0 => Refusal::HelloFirst,
                1 => Refusal::Malformed,
                2 => Refusal::Busy,
                other => {
                    return Err(WireError::UnknownTag {
                        what: "refusal",
                        tag: other,
                    });
                }
            }),
            5 => Self::Stopping,
            tag => return Err(WireError::UnknownTag { what: "reply", tag }),
        };
        end(reader)?;
        Ok(reply)
    }
}

/// The byte every message ends with, so a body cut at a value's edge is still caught.
const END: u8 = 0xA5;

/// Checks that the message ends with [`END`] and nothing after it.
///
/// # Errors
///
/// [`WireError::Truncated`] without the end byte, [`WireError::OutOfRange`] for another byte
/// there, [`WireError::Trailing`] after it.
fn end(mut reader: Reader<'_>) -> Result<(), WireError> {
    let byte = reader.u8()?;
    if byte != END {
        return Err(WireError::OutOfRange {
            what: "end byte",
            value: u32::from(byte),
        });
    }
    reader.finish()
}

#[cfg(test)]
mod tests {
    use aurion_core::{
        Brightness, Direction, EffectKind, FanCount, LedCount, Lighting, Param, ParamId, ProductId,
        Rgb8, RoomPoint, RunAcross, Speed, StripLength, Topology, VariantArray, VendorId,
    };

    use super::*;
    use crate::wire::VERSION;
    use crate::{
        Control, Device, DeviceId, DeviceKind, Fault, Hardware, ProtoError, Reach, Target, Unit,
        Zone,
    };

    /// Returns a list of devices of every shape the list can hold.
    ///
    /// Fans with a hardware id and a place, a counted and an uncounted labelled strip, a single
    /// light, a faulted device reaching one colour per header, and an unsupported card.
    ///
    /// # Panics
    ///
    /// Never: the counts fit and the ids differ.
    fn every_shape() -> DeviceList {
        let lighting = Lighting {
            brightness: Brightness::new(40).unwrap(),
            run: RunAcross::WholeLayout,
            ..Lighting::of(EffectKind::Wave)
        };
        let hub = Device::new(
            DeviceId::new(7),
            "Hub".to_owned(),
            "Lian Li".to_owned(),
            DeviceKind::FanHub,
            Control::Driven(lighting),
        )
        .with_hardware(Hardware {
            controller: "ENE 6K77".to_owned(),
            vendor: VendorId(0x0CF2),
            product: ProductId(0xA102),
        })
        .with_place(RoomPoint::new(-3, 40))
        .with_zone(Zone::new(
            "Fans".to_owned(),
            Topology::Fans {
                fans: FanCount::new(2).unwrap(),
                outer: LedCount::clamped(6),
                inner: LedCount::clamped(4),
            },
        ));
        let counted = StripLength::unset(LedCount::clamped(256))
            .with_count(LedCount::clamped(30))
            .unwrap();
        let labelled = Zone::new("Header 1".to_owned(), Topology::Strip(counted))
            .with_label("D_LED1".to_owned());
        let board = Device::new(
            DeviceId::new(9),
            "Board".to_owned(),
            "Gigabyte".to_owned(),
            DeviceKind::Motherboard,
            Control::Faulted {
                fault: Fault::Lost,
                lighting: Lighting::of(EffectKind::Gradient),
            },
        )
        .with_caveat("a caveat".to_owned())
        .with_reach(Reach::OneColourPer(Unit::Header))
        .with_zone(labelled)
        .with_zone(Zone::new(
            "Header 2".to_owned(),
            Topology::Strip(StripLength::unset(LedCount::clamped(1024))),
        ))
        .with_zone(Zone::new("Logo".to_owned(), Topology::Single));
        let card = Device::new(
            DeviceId::new(3),
            "Card".to_owned(),
            "Sapphire".to_owned(),
            DeviceKind::Graphics,
            Control::Unsupported,
        );
        DeviceList::new(vec![hub, board, card]).unwrap()
    }

    /// Returns every command, one of each kind and each kind of parameter value.
    ///
    /// # Panics
    ///
    /// Never: the values are in range.
    fn every_command() -> Vec<Command> {
        let one = Target::Device(DeviceId::new(2));
        vec![
            Command::SetEffect {
                target: Target::AllDevices,
                effect: EffectKind::Aurora,
            },
            Command::SetParam {
                target: one,
                param: Param::Colour2(Rgb8::new(1, 2, 3)),
            },
            Command::SetParam {
                target: one,
                param: Param::Direction(Direction::UpRight),
            },
            Command::SetParam {
                target: one,
                param: Param::Speed(Speed::new(9).unwrap()),
            },
            Command::SetBrightness {
                target: one,
                brightness: Brightness::new(50).unwrap(),
            },
            Command::SetRunAcross {
                target: one,
                run: RunAcross::WholeLayout,
            },
            Command::SetLighting {
                target: Target::AllDevices,
                lighting: Lighting::of(EffectKind::Comet),
            },
            Command::SetStripCounts {
                device: DeviceId::new(4),
                counts: vec![LedCount::clamped(20), LedCount::clamped(0)],
            },
            Command::SetLayoutPosition {
                device: DeviceId::new(4),
                at: RoomPoint::new(-7, 99),
            },
            Command::ResetLayout,
            Command::ApplyToAll {
                from: DeviceId::new(5),
            },
        ]
    }

    /// Returns every refusal of a command, each model refusal included.
    fn every_refusal() -> Vec<CommandError> {
        let id = DeviceId::new(6);
        vec![
            CommandError::UnknownDevice(id),
            CommandError::NotDrivable(id),
            CommandError::CountsNotSet(id),
            CommandError::NothingReady,
            CommandError::Faulted {
                device: id,
                fault: Fault::NoAnswer,
            },
            CommandError::ParamNotTaken {
                device: id,
                effect: EffectKind::Solid,
                param: ParamId::Density,
            },
            CommandError::Model(ProtoError::DuplicateDevice(id)),
            CommandError::Model(ProtoError::UnknownDevice(id)),
            CommandError::Model(ProtoError::TooManyLeds {
                device: id,
                zone: 2,
                count: LedCount::clamped(30),
                max: LedCount::clamped(20),
            }),
            CommandError::Model(ProtoError::TooManyDevices { count: 65 }),
            CommandError::Model(ProtoError::TooManyZones {
                device: id,
                count: 33,
            }),
            CommandError::Model(ProtoError::StripCountMismatch {
                expected: 3,
                got: 1,
            }),
        ]
    }

    /// Returns every reply, one of each kind and every refusal.
    fn every_reply() -> Vec<Reply> {
        let mut replies = vec![
            Reply::Welcome,
            Reply::State {
                version: StateVersion(12),
                devices: every_shape(),
            },
            Reply::Applied {
                version: StateVersion(u64::MAX),
            },
            Reply::Refusal(Refusal::HelloFirst),
            Reply::Refusal(Refusal::Malformed),
            Reply::Refusal(Refusal::Busy),
            Reply::Stopping,
        ];
        replies.extend(every_refusal().into_iter().map(Reply::Refused));
        replies
    }

    /// Returns which kind of request `request` is, by an exhaustive match, so a new kind must
    /// be added here and to the lists the tests send.
    const fn request_kind(request: &Request) -> usize {
        match request {
            Request::Hello => 0,
            Request::ListDevices => 1,
            Request::Apply(_) => 2,
            Request::Watch { .. } => 3,
            Request::Rescan => 4,
            Request::Stop => 5,
        }
    }

    /// Returns which kind of reply `reply` is, by an exhaustive match.
    const fn reply_kind(reply: &Reply) -> usize {
        match reply {
            Reply::Welcome => 0,
            Reply::State { .. } => 1,
            Reply::Applied { .. } => 2,
            Reply::Refused(_) => 3,
            Reply::Refusal(_) => 4,
            Reply::Stopping => 5,
        }
    }

    /// Returns which kind of command `command` is, by an exhaustive match.
    const fn command_kind(command: &Command) -> usize {
        match command {
            Command::SetEffect { .. } => 0,
            Command::SetParam { .. } => 1,
            Command::SetBrightness { .. } => 2,
            Command::SetRunAcross { .. } => 3,
            Command::SetLighting { .. } => 4,
            Command::SetStripCounts { .. } => 5,
            Command::SetLayoutPosition { .. } => 6,
            Command::ResetLayout => 7,
            Command::ApplyToAll { .. } => 8,
        }
    }

    /// Returns which kind of refusal `error` is, by an exhaustive match.
    const fn refusal_kind(error: &CommandError) -> usize {
        match error {
            CommandError::UnknownDevice(_) => 0,
            CommandError::NotDrivable(_) => 1,
            CommandError::Faulted { .. } => 2,
            CommandError::CountsNotSet(_) => 3,
            CommandError::NothingReady => 4,
            CommandError::ParamNotTaken { .. } => 5,
            CommandError::Model(_) => 6,
        }
    }

    /// Checks that `items` hold every kind `kind` names, 0 to `last`.
    ///
    /// # Panics
    ///
    /// When a kind is missing.
    fn assert_covers<T>(items: &[T], kind: impl Fn(&T) -> usize, last: usize) {
        let mut seen: Vec<usize> = items.iter().map(kind).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, (0..=last).collect::<Vec<_>>());
    }

    /// Checks that the test lists hold every kind of command, refusal and reply.
    ///
    /// # Panics
    ///
    /// When a list misses a kind.
    #[test]
    fn the_lists_hold_every_kind() {
        assert_covers(&every_command(), command_kind, 8);
        assert_covers(&every_refusal(), refusal_kind, 6);
        assert_covers(&every_reply(), reply_kind, 5);
    }

    /// Checks that every variant of `T` goes on the wire as the tag written beside it.
    ///
    /// # Panics
    ///
    /// When a tag differs or a variant has none.
    fn tags<T: VariantArray + PartialEq + std::fmt::Debug>(expected: &[(T, u8)]) {
        assert_eq!(
            expected.len(),
            T::VARIANTS.len(),
            "a variant has no tag here"
        );
        for (value, tag) in expected {
            let mut writer = Writer::new(0);
            crate::codec::put_variant(&mut writer, value);
            assert_eq!(writer.finish(), [VERSION, 0, *tag], "{value:?}");
        }
    }

    /// Checks the wire tag of every variant of every enum sent by its index, written out, so a
    /// reordered enum fails here rather than between a window and a service of other builds.
    ///
    /// # Panics
    ///
    /// When a tag moved or a variant is missing.
    #[test]
    fn enum_tags_are_written_out() {
        use aurion_core::{Direction as D, EffectKind as E, ParamId as P, RunAcross as R};
        tags(&[
            (E::Solid, 0),
            (E::Breathing, 1),
            (E::Rainbow, 2),
            (E::Wave, 3),
            (E::ColourCycle, 4),
            (E::Gradient, 5),
            (E::Comet, 6),
            (E::Twinkle, 7),
            (E::Chase, 8),
            (E::Aurora, 9),
        ]);
        tags(&[
            (D::Forward, 0),
            (D::Backward, 1),
            (D::Down, 2),
            (D::Up, 3),
            (D::DownRight, 4),
            (D::UpRight, 5),
        ]);
        tags(&[(R::EachDevice, 0), (R::WholeLayout, 1)]);
        tags(&[
            (P::Colour, 0),
            (P::Colour2, 1),
            (P::Speed, 2),
            (P::Direction, 3),
            (P::Size, 4),
            (P::Density, 5),
        ]);
        tags(&[
            (DeviceKind::FanHub, 0),
            (DeviceKind::Motherboard, 1),
            (DeviceKind::Graphics, 2),
        ]);
        tags(&[
            (Fault::NotOpened, 0),
            (Fault::AlreadyDriven, 1),
            (Fault::UnknownReply, 2),
            (Fault::WriteFailed, 3),
            (Fault::NoAnswer, 4),
            (Fault::Lost, 5),
        ]);
        tags(&[(Unit::Port, 0), (Unit::Header, 1), (Unit::Card, 2)]);
    }

    /// Checks that every request and reply comes back as it went.
    ///
    /// Every variant of the enums sent by index survives the trip too.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_message_round_trips() {
        let mut requests = vec![
            Request::Hello,
            Request::ListDevices,
            Request::Watch {
                since: StateVersion(3),
            },
            Request::Rescan,
            Request::Stop,
        ];
        requests.extend(every_command().into_iter().map(Request::Apply));
        requests.extend(EffectKind::VARIANTS.iter().map(|effect| {
            Request::Apply(Command::SetEffect {
                target: Target::AllDevices,
                effect: *effect,
            })
        }));
        assert_covers(&requests, request_kind, 5);
        for request in requests {
            assert_eq!(Request::decode(&request.encode()), Ok(request));
        }
        for reply in every_reply() {
            assert_eq!(Reply::decode(&reply.encode()), Ok(reply));
        }
        for fault in Fault::VARIANTS {
            let mut list = every_shape();
            list.fault(DeviceId::new(7), *fault, "the cause".to_owned())
                .unwrap();
            let state = Reply::State {
                version: StateVersion(1),
                devices: list,
            };
            assert_eq!(Reply::decode(&state.encode()), Ok(state));
        }
    }

    /// Checks messages against written-out bytes: version, tag, body little-endian, end byte.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn messages_have_their_documented_bytes() {
        assert_eq!(Request::Hello.encode(), [2, 0, 0xA5]);
        let watch = Request::Watch {
            since: StateVersion(0x0102),
        };
        assert_eq!(watch.encode(), [2, 3, 0x02, 0x01, 0, 0, 0, 0, 0, 0, 0xA5]);
        let dim = Command::SetBrightness {
            target: Target::Device(DeviceId::new(7)),
            brightness: Brightness::new(50).unwrap(),
        };
        assert_eq!(
            Request::Apply(dim).encode(),
            [2, 2, 2, 1, 7, 0, 0, 0, 50, 0xA5]
        );
        assert_eq!(
            Reply::Refused(CommandError::NothingReady).encode(),
            [2, 3, 3, 0xA5]
        );
        assert_eq!(Request::Rescan.encode(), [2, 4, 0xA5]);
        assert_eq!(Request::Stop.encode(), [2, 5, 0xA5]);
        assert_eq!(Reply::Stopping.encode(), [2, 5, 0xA5]);
        let tagged = Request::Apply(Command::SetEffect {
            target: Target::AllDevices,
            effect: EffectKind::Aurora,
        });
        assert_eq!(tagged.encode(), [2, 2, 0, 0, 9, 0xA5]);
    }

    /// Checks one refusal per way a request can be wrong.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn bad_requests_are_refused() {
        let refused = |bytes: &[u8]| Request::decode(bytes).err();
        assert_eq!(
            refused(&[]),
            Some(WireError::Truncated { need: 1, left: 0 })
        );
        assert_eq!(
            refused(&[1, 0, 0xA5]),
            Some(WireError::BadVersion { got: 1 })
        );
        assert_eq!(
            refused(&[2, 9, 0xA5]),
            Some(WireError::UnknownTag {
                what: "request",
                tag: 9
            })
        );
        assert_eq!(
            refused(&[2, 2, 42, 0xA5]),
            Some(WireError::UnknownTag {
                what: "command",
                tag: 42
            })
        );
        assert_eq!(
            refused(&[2, 2, 2, 1, 7, 0, 0, 0, 101, 0xA5]),
            Some(WireError::OutOfRange {
                what: "brightness",
                value: 101
            })
        );
        assert_eq!(
            refused(&[2, 3, 1, 0, 0]),
            Some(WireError::Truncated { need: 8, left: 3 })
        );
        assert_eq!(
            refused(&[2, 0]),
            Some(WireError::Truncated { need: 1, left: 0 })
        );
        assert_eq!(
            refused(&[2, 0, 0x00]),
            Some(WireError::OutOfRange {
                what: "end byte",
                value: 0
            })
        );
        assert_eq!(
            refused(&[2, 0, 0xA5, 0]),
            Some(WireError::Trailing { extra: 1 })
        );
        assert_eq!(
            refused(&[2, 2, 5, 4, 0, 0, 0, 33, 0, 0, 0]),
            Some(WireError::OutOfRange {
                what: "strip counts",
                value: 33
            })
        );
    }

    /// Returns the head of a state reply at version 1 holding `devices` devices.
    fn state_head(devices: usize) -> Writer {
        let mut writer = Writer::new(1);
        writer.u64(1);
        writer.count(devices);
        writer
    }

    /// Writes a device `id` up to its zone count: names, a graphics card that is unsupported,
    /// every LED, no hardware, no place, no caveat, no cause.
    fn bare_device(writer: &mut Writer, id: u32, zones: usize) {
        writer.u32(id);
        writer.text("A");
        writer.text("B");
        for byte in [2, 1, 0, 0, 0, 0, 0] {
            writer.u8(byte);
        }
        writer.count(zones);
    }

    /// Checks that a device list the model refuses, or one too large, is refused whole.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn bad_device_lists_are_refused() {
        let mut twice = state_head(2);
        bare_device(&mut twice, 5, 0);
        bare_device(&mut twice, 5, 0);
        twice.u8(END);
        assert_eq!(
            Reply::decode(&twice.finish()),
            Err(WireError::Model(ProtoError::DuplicateDevice(
                DeviceId::new(5)
            )))
        );
        assert_eq!(
            Reply::decode(&state_head(65).finish()),
            Err(WireError::OutOfRange {
                what: "devices",
                value: 65
            })
        );
        let mut huge = state_head(1);
        bare_device(&mut huge, 1, 32);
        for _ in 0..32 {
            huge.text("Z");
            huge.u8(0);
            huge.u8(0);
            huge.u8(16);
            huge.u16(1024);
            huge.u16(1024);
        }
        assert!(matches!(
            Reply::decode(&huge.finish()),
            Err(WireError::OutOfRange { what: "LEDs", .. })
        ));
    }

    /// Checks that every cut of a valid reply is refused, and every byte of it changed is
    /// refused or read, never a panic.
    ///
    /// # Panics
    ///
    /// When a cut frame decodes.
    #[test]
    fn cut_and_changed_frames_never_panic() {
        for reply in every_reply() {
            let frame = reply.encode();
            for cut in 0..frame.len() {
                assert!(Reply::decode(&frame[..cut]).is_err());
            }
            for at in 0..frame.len() {
                for flip in [0x01, 0x80, 0xFF] {
                    let mut changed = frame.clone();
                    changed[at] ^= flip;
                    drop(Reply::decode(&changed));
                }
            }
        }
    }
}
