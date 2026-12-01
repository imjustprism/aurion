//! The wire form of the device model: commands, refusals and the device list.
//!
//! An enum with a derived variant list goes as its index in that list; every other enum has its
//! tags written out here, both ways. Every value is checked by its own type's constructor as it
//! is read, so a decoded value holds the same promises as one built in code.

use aurion_core::{
    Brightness, Density, DeviceId, Direction, EffectKind, EffectParams, FanCount, LedCount,
    Lighting, Param, ParamId, ProductId, Rgb8, RoomPoint, RunAcross, Size, Speed, StripLength,
    Topology, VariantArray, VendorId,
};

use crate::wire::{MAX_NOTE, Reader, WireError, Writer};
use crate::{
    Command, CommandError, Control, Device, DeviceKind, DeviceList, Hardware, MAX_DEVICES,
    MAX_ZONES, ProtoError, Reach, Target, Zone,
};

/// The most LEDs a decoded device list holds over all its zones: far past any one PC's, low
/// enough that a hostile list cannot balloon the colours held for them.
pub const MAX_LEDS: usize = 65_536;

/// Writes `value` as its index in its type's variant list.
pub(crate) fn put_variant<T: VariantArray + PartialEq>(writer: &mut Writer, value: &T) {
    let index = T::VARIANTS.iter().position(|each| each == value);
    writer.u8(index
        .and_then(|at| u8::try_from(at).ok())
        .unwrap_or(u8::MAX));
}

/// Reads a value of `T` by its index in the variant list.
///
/// # Errors
///
/// [`WireError::UnknownTag`] past the list's end.
fn get_variant<T: VariantArray + Copy>(
    reader: &mut Reader<'_>,
    what: &'static str,
) -> Result<T, WireError> {
    let tag = reader.u8()?;
    T::VARIANTS
        .get(usize::from(tag))
        .copied()
        .ok_or(WireError::UnknownTag { what, tag })
}

/// Writes a colour as red, green, blue.
fn put_rgb(writer: &mut Writer, colour: Rgb8) {
    for channel in [colour.r, colour.g, colour.b] {
        writer.u8(channel);
    }
}

/// Reads a colour.
///
/// # Errors
///
/// [`WireError::Truncated`] when fewer than three bytes are left.
fn get_rgb(reader: &mut Reader<'_>) -> Result<Rgb8, WireError> {
    Ok(Rgb8::new(reader.u8()?, reader.u8()?, reader.u8()?))
}

/// Returns the error for a `value` of `what` that its type refuses.
fn out_of_range(what: &'static str, value: impl Into<u32>) -> WireError {
    WireError::OutOfRange {
        what,
        value: value.into(),
    }
}

/// Reads a step of `what` and builds it with `make`.
///
/// # Errors
///
/// [`WireError::OutOfRange`] when `make` refuses it.
fn get_step<T, E>(
    reader: &mut Reader<'_>,
    what: &'static str,
    make: impl FnOnce(u8) -> Result<T, E>,
) -> Result<T, WireError> {
    let step = reader.u8()?;
    make(step).map_err(|_| out_of_range(what, step))
}

/// Writes a parameter: its id's index, then its value.
fn put_param(writer: &mut Writer, param: Param) {
    put_variant(writer, &param.id());
    match param {
        Param::Colour(colour) | Param::Colour2(colour) => put_rgb(writer, colour),
        Param::Direction(direction) => put_variant(writer, &direction),
        Param::Speed(_) | Param::Size(_) | Param::Density(_) => {
            writer.u8(param.step().unwrap_or(0));
        }
    }
}

/// Reads a parameter.
///
/// # Errors
///
/// [`WireError`] for an unknown id or direction, or a step out of its range.
fn get_param(reader: &mut Reader<'_>) -> Result<Param, WireError> {
    let id: ParamId = get_variant(reader, "parameter")?;
    Ok(match id {
        ParamId::Colour => Param::Colour(get_rgb(reader)?),
        ParamId::Colour2 => Param::Colour2(get_rgb(reader)?),
        ParamId::Direction => Param::Direction(get_variant(reader, "direction")?),
        ParamId::Speed => Param::Speed(get_step(reader, "speed", Speed::new)?),
        ParamId::Size => Param::Size(get_step(reader, "size", Size::new)?),
        ParamId::Density => Param::Density(get_step(reader, "density", Density::new)?),
    })
}

/// Writes a lighting: effect, both colours, speed, direction, size, density, brightness, run.
fn put_lighting(writer: &mut Writer, lighting: &Lighting) {
    let params = &lighting.params;
    put_variant(writer, &lighting.effect);
    put_rgb(writer, params.colour);
    put_rgb(writer, params.colour2);
    writer.u8(params.speed.get());
    put_variant(writer, &params.direction);
    writer.u8(params.size.get());
    writer.u8(params.density.get());
    writer.u8(lighting.brightness.percent());
    put_variant(writer, &lighting.run);
}

/// Reads a lighting.
///
/// # Errors
///
/// [`WireError`] for an unknown effect, direction or run, or a value out of its range.
fn get_lighting(reader: &mut Reader<'_>) -> Result<Lighting, WireError> {
    let effect: EffectKind = get_variant(reader, "effect")?;
    let params = EffectParams {
        colour: get_rgb(reader)?,
        colour2: get_rgb(reader)?,
        speed: get_step(reader, "speed", Speed::new)?,
        direction: get_variant::<Direction>(reader, "direction")?,
        size: get_step(reader, "size", Size::new)?,
        density: get_step(reader, "density", Density::new)?,
    };
    let brightness = get_step(reader, "brightness", |step| Brightness::new(step).ok_or(()))?;
    let run: RunAcross = get_variant(reader, "run")?;
    Ok(Lighting {
        effect,
        params,
        brightness,
        run,
    })
}

/// Writes which devices a command targets.
fn put_target(writer: &mut Writer, target: Target) {
    match target {
        Target::AllDevices => writer.u8(0),
        Target::Device(id) => {
            writer.u8(1);
            writer.u32(id.get());
        }
    }
}

/// Reads which devices a command targets.
///
/// # Errors
///
/// [`WireError::UnknownTag`] for a tag other than 0 or 1.
fn get_target(reader: &mut Reader<'_>) -> Result<Target, WireError> {
    match reader.u8()? {
        0 => Ok(Target::AllDevices),
        1 => Ok(Target::Device(DeviceId::new(reader.u32()?))),
        tag => Err(WireError::UnknownTag {
            what: "target",
            tag,
        }),
    }
}

/// Reads an LED count of `what`.
///
/// # Errors
///
/// [`WireError::OutOfRange`] above [`LedCount::MAX`].
fn get_leds(reader: &mut Reader<'_>, what: &'static str) -> Result<LedCount, WireError> {
    let count = reader.u16()?;
    LedCount::new(count).ok_or_else(|| out_of_range(what, count))
}

/// Writes a point.
fn put_point(writer: &mut Writer, at: RoomPoint) {
    writer.i32(at.x);
    writer.i32(at.y);
}

/// Reads a point.
///
/// # Errors
///
/// [`WireError::Truncated`] when fewer than eight bytes are left.
fn get_point(reader: &mut Reader<'_>) -> Result<RoomPoint, WireError> {
    Ok(RoomPoint::new(reader.i32()?, reader.i32()?))
}

/// Writes `command`: its tag, then its fields.
pub(crate) fn put_command(writer: &mut Writer, command: &Command) {
    match command {
        Command::SetEffect { target, effect } => {
            writer.u8(0);
            put_target(writer, *target);
            put_variant(writer, effect);
        }
        Command::SetParam { target, param } => {
            writer.u8(1);
            put_target(writer, *target);
            put_param(writer, *param);
        }
        Command::SetBrightness { target, brightness } => {
            writer.u8(2);
            put_target(writer, *target);
            writer.u8(brightness.percent());
        }
        Command::SetRunAcross { target, run } => {
            writer.u8(3);
            put_target(writer, *target);
            put_variant(writer, run);
        }
        Command::SetLighting { target, lighting } => {
            writer.u8(4);
            put_target(writer, *target);
            put_lighting(writer, lighting);
        }
        Command::SetStripCounts { device, counts } => {
            writer.u8(5);
            writer.u32(device.get());
            writer.count(counts.len());
            for count in counts {
                writer.u16(count.value());
            }
        }
        Command::SetLayoutPosition { device, at } => {
            writer.u8(6);
            writer.u32(device.get());
            put_point(writer, *at);
        }
        Command::ResetLayout => writer.u8(7),
        Command::ApplyToAll { from } => {
            writer.u8(8);
            writer.u32(from.get());
        }
    }
}

/// Reads a command.
///
/// # Errors
///
/// [`WireError`] for an unknown tag, a value out of its range or more strip counts than a
/// device has zones.
pub(crate) fn get_command(reader: &mut Reader<'_>) -> Result<Command, WireError> {
    let device = |from: &mut Reader<'_>| from.u32().map(DeviceId::new);
    Ok(match reader.u8()? {
        0 => Command::SetEffect {
            target: get_target(reader)?,
            effect: get_variant(reader, "effect")?,
        },
        1 => Command::SetParam {
            target: get_target(reader)?,
            param: get_param(reader)?,
        },
        2 => Command::SetBrightness {
            target: get_target(reader)?,
            brightness: get_step(reader, "brightness", |step| Brightness::new(step).ok_or(()))?,
        },
        3 => Command::SetRunAcross {
            target: get_target(reader)?,
            run: get_variant(reader, "run")?,
        },
        4 => Command::SetLighting {
            target: get_target(reader)?,
            lighting: get_lighting(reader)?,
        },
        5 => {
            let id = device(reader)?;
            let count = reader.count("strip counts", MAX_ZONES)?;
            let counts = (0..count)
                .map(|_| get_leds(reader, "strip count"))
                .collect::<Result<_, _>>()?;
            Command::SetStripCounts { device: id, counts }
        }
        6 => Command::SetLayoutPosition {
            device: device(reader)?,
            at: get_point(reader)?,
        },
        7 => Command::ResetLayout,
        8 => Command::ApplyToAll {
            from: device(reader)?,
        },
        tag => {
            return Err(WireError::UnknownTag {
                what: "command",
                tag,
            });
        }
    })
}

/// Writes a refusal of the device model.
fn put_proto_error(writer: &mut Writer, error: &ProtoError) {
    match *error {
        ProtoError::DuplicateDevice(id) => {
            writer.u8(0);
            writer.u32(id.get());
        }
        ProtoError::UnknownDevice(id) => {
            writer.u8(1);
            writer.u32(id.get());
        }
        ProtoError::TooManyLeds {
            device,
            zone,
            count,
            max,
        } => {
            writer.u8(2);
            writer.u32(device.get());
            writer.count(zone);
            writer.u16(count.value());
            writer.u16(max.value());
        }
        ProtoError::TooManyDevices { count } => {
            writer.u8(3);
            writer.count(count);
        }
        ProtoError::TooManyZones { device, count } => {
            writer.u8(4);
            writer.u32(device.get());
            writer.count(count);
        }
        ProtoError::StripCountMismatch { expected, got } => {
            writer.u8(5);
            writer.count(expected);
            writer.count(got);
        }
    }
}

/// Reads a refusal of the device model.
///
/// # Errors
///
/// [`WireError`] for an unknown tag or a count out of its range.
fn get_proto_error(reader: &mut Reader<'_>) -> Result<ProtoError, WireError> {
    let any = usize::MAX;
    Ok(match reader.u8()? {
        0 => ProtoError::DuplicateDevice(DeviceId::new(reader.u32()?)),
        1 => ProtoError::UnknownDevice(DeviceId::new(reader.u32()?)),
        2 => ProtoError::TooManyLeds {
            device: DeviceId::new(reader.u32()?),
            zone: reader.count("zone", any)?,
            count: get_leds(reader, "LED count")?,
            max: get_leds(reader, "LED count")?,
        },
        3 => ProtoError::TooManyDevices {
            count: reader.count("devices", any)?,
        },
        4 => ProtoError::TooManyZones {
            device: DeviceId::new(reader.u32()?),
            count: reader.count("zones", any)?,
        },
        5 => ProtoError::StripCountMismatch {
            expected: reader.count("strip counts", any)?,
            got: reader.count("strip counts", any)?,
        },
        tag => {
            return Err(WireError::UnknownTag {
                what: "model refusal",
                tag,
            });
        }
    })
}

/// Writes why a command was refused.
pub(crate) fn put_command_error(writer: &mut Writer, error: &CommandError) {
    match error {
        CommandError::UnknownDevice(id) => {
            writer.u8(0);
            writer.u32(id.get());
        }
        CommandError::NotDrivable(id) => {
            writer.u8(1);
            writer.u32(id.get());
        }
        CommandError::CountsNotSet(id) => {
            writer.u8(2);
            writer.u32(id.get());
        }
        CommandError::NothingReady => writer.u8(3),
        CommandError::Faulted { device, fault } => {
            writer.u8(6);
            writer.u32(device.get());
            put_variant(writer, fault);
        }
        CommandError::ParamNotTaken {
            device,
            effect,
            param,
        } => {
            writer.u8(4);
            writer.u32(device.get());
            put_variant(writer, effect);
            put_variant(writer, param);
        }
        CommandError::Model(error) => {
            writer.u8(5);
            put_proto_error(writer, error);
        }
    }
}

/// Reads why a command was refused.
///
/// # Errors
///
/// [`WireError`] for an unknown tag or a value out of its range.
pub(crate) fn get_command_error(reader: &mut Reader<'_>) -> Result<CommandError, WireError> {
    Ok(match reader.u8()? {
        0 => CommandError::UnknownDevice(DeviceId::new(reader.u32()?)),
        1 => CommandError::NotDrivable(DeviceId::new(reader.u32()?)),
        2 => CommandError::CountsNotSet(DeviceId::new(reader.u32()?)),
        3 => CommandError::NothingReady,
        4 => CommandError::ParamNotTaken {
            device: DeviceId::new(reader.u32()?),
            effect: get_variant(reader, "effect")?,
            param: get_variant(reader, "parameter")?,
        },
        5 => CommandError::Model(get_proto_error(reader)?),
        6 => CommandError::Faulted {
            device: DeviceId::new(reader.u32()?),
            fault: get_variant(reader, "fault")?,
        },
        tag => {
            return Err(WireError::UnknownTag {
                what: "command refusal",
                tag,
            });
        }
    })
}

/// Writes a zone's topology.
fn put_topology(writer: &mut Writer, topology: Topology) {
    match topology {
        Topology::Fans { fans, inner, outer } => {
            writer.u8(0);
            writer.u8(u8::try_from(fans.get()).unwrap_or(FanCount::MAX));
            writer.u16(inner.value());
            writer.u16(outer.value());
        }
        Topology::Strip(length) => {
            writer.u8(1);
            writer.u16(length.max().value());
            match length.count() {
                None => writer.u8(0),
                Some(count) => {
                    writer.u8(1);
                    writer.u16(count.value());
                }
            }
        }
        Topology::Single => writer.u8(2),
    }
}

/// Reads a zone's topology.
///
/// # Errors
///
/// [`WireError`] for an unknown tag or a count out of its range.
fn get_topology(reader: &mut Reader<'_>) -> Result<Topology, WireError> {
    Ok(match reader.u8()? {
        0 => {
            let fans = reader.u8()?;
            Topology::Fans {
                fans: FanCount::new(fans).ok_or_else(|| out_of_range("fans", fans))?,
                inner: get_leds(reader, "inner LEDs")?,
                outer: get_leds(reader, "outer LEDs")?,
            }
        }
        1 => {
            let unset = StripLength::unset(get_leds(reader, "strip maximum")?);
            match reader.u8()? {
                0 => Topology::Strip(unset),
                1 => {
                    let count = get_leds(reader, "strip count")?;
                    let length = unset
                        .with_count(count)
                        .map_err(|_| out_of_range("strip count", count.value()))?;
                    Topology::Strip(length)
                }
                tag => {
                    return Err(WireError::UnknownTag {
                        what: "strip count",
                        tag,
                    });
                }
            }
        }
        2 => Topology::Single,
        tag => {
            return Err(WireError::UnknownTag {
                what: "topology",
                tag,
            });
        }
    })
}

/// Writes a device: id, names, kind, control, reach, hardware, place, then its zones.
fn put_device(writer: &mut Writer, device: &Device) {
    writer.u32(device.id().get());
    writer.text(&device.name);
    writer.text(&device.vendor);
    put_variant(writer, &device.kind);
    match device.control {
        Control::Driven(lighting) => {
            writer.u8(0);
            put_lighting(writer, &lighting);
        }
        Control::Unsupported => writer.u8(1),
        Control::Faulted { fault, lighting } => {
            writer.u8(2);
            put_variant(writer, &fault);
            put_lighting(writer, &lighting);
        }
    }
    match device.reach {
        Reach::EveryLed => writer.u8(0),
        Reach::OneColourPer(unit) => {
            writer.u8(1);
            put_variant(writer, &unit);
        }
    }
    match &device.hardware {
        None => writer.u8(0),
        Some(hardware) => {
            writer.u8(1);
            writer.text(&hardware.controller);
            writer.u16(hardware.vendor.0);
            writer.u16(hardware.product.0);
        }
    }
    match device.place() {
        None => writer.u8(0),
        Some(at) => {
            writer.u8(1);
            put_point(writer, at);
        }
    }
    for note in [device.caveat.as_deref(), device.cause()] {
        match note {
            None => writer.u8(0),
            Some(note) => {
                writer.u8(1);
                writer.text_up_to(note, MAX_NOTE);
            }
        }
    }
    writer.count(device.zones().len());
    for zone in device.zones() {
        writer.text(zone.name());
        match zone.label() {
            None => writer.u8(0),
            Some(label) => {
                writer.u8(1);
                writer.text(label);
            }
        }
        put_topology(writer, zone.topology());
    }
}

/// Reads whether an optional value follows.
///
/// # Errors
///
/// [`WireError::UnknownTag`] for a flag other than 0 or 1.
fn get_some(reader: &mut Reader<'_>, what: &'static str) -> Result<bool, WireError> {
    match reader.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        tag => Err(WireError::UnknownTag { what, tag }),
    }
}

/// Reads a device's control.
///
/// # Errors
///
/// [`WireError`] for an unknown tag or a lighting value out of its range.
fn get_control(reader: &mut Reader<'_>) -> Result<Control, WireError> {
    Ok(match reader.u8()? {
        0 => Control::Driven(get_lighting(reader)?),
        1 => Control::Unsupported,
        2 => Control::Faulted {
            fault: get_variant(reader, "fault")?,
            lighting: get_lighting(reader)?,
        },
        tag => {
            return Err(WireError::UnknownTag {
                what: "control",
                tag,
            });
        }
    })
}

/// Reads a device, adding its LEDs to `leds` and refusing a list past [`MAX_LEDS`].
///
/// # Errors
///
/// [`WireError`] for any value out of its range, an unknown tag, or too many zones or LEDs.
fn get_device(reader: &mut Reader<'_>, leds: &mut usize) -> Result<Device, WireError> {
    let id = DeviceId::new(reader.u32()?);
    let (name, vendor) = (reader.text()?, reader.text()?);
    let kind: DeviceKind = get_variant(reader, "device kind")?;
    let control = get_control(reader)?;
    let reach = if get_some(reader, "reach")? {
        Reach::OneColourPer(get_variant(reader, "unit")?)
    } else {
        Reach::EveryLed
    };
    let mut device = Device::new(id, name, vendor, kind, control).with_reach(reach);
    if get_some(reader, "hardware")? {
        device = device.with_hardware(Hardware {
            controller: reader.text()?,
            vendor: VendorId(reader.u16()?),
            product: ProductId(reader.u16()?),
        });
    }
    if get_some(reader, "place")? {
        device = device.with_place(get_point(reader)?);
    }
    device.caveat = get_some(reader, "caveat")?
        .then(|| reader.text_up_to(MAX_NOTE))
        .transpose()?;
    device.cause = get_some(reader, "cause")?
        .then(|| reader.text_up_to(MAX_NOTE))
        .transpose()?;
    for _ in 0..reader.count("zones", MAX_ZONES)? {
        let zone_name = reader.text()?;
        let label = get_some(reader, "label")?
            .then(|| reader.text())
            .transpose()?;
        let topology = get_topology(reader)?;
        *leds = leds.saturating_add(topology.led_count().unwrap_or(0));
        if *leds > MAX_LEDS {
            return Err(out_of_range(
                "LEDs",
                u32::try_from(*leds).unwrap_or(u32::MAX),
            ));
        }
        let zone = Zone::new(zone_name, topology);
        device = device.with_zone(match label {
            None => zone,
            Some(label) => zone.with_label(label),
        });
    }
    Ok(device)
}

/// Writes every device of `list`, in order.
pub(crate) fn put_list(writer: &mut Writer, list: &DeviceList) {
    writer.count(list.devices().len());
    for device in list.devices() {
        put_device(writer, device);
    }
}

/// Reads a device list.
///
/// # Errors
///
/// [`WireError`] for any value out of its range, too many devices, zones or LEDs, and
/// [`WireError::Model`] when the list refuses its devices, such as two with one id.
pub(crate) fn get_list(reader: &mut Reader<'_>) -> Result<DeviceList, WireError> {
    let count = reader.count("devices", MAX_DEVICES)?;
    let mut leds = 0;
    let mut devices = Vec::with_capacity(count);
    for _ in 0..count {
        devices.push(get_device(reader, &mut leds)?);
    }
    DeviceList::new(devices).map_err(WireError::Model)
}
