//! Profiles: named snapshots of the lighting, kept as TOML files beside the preferences.
//!
//! A profile holds each device's effect, parameters, brightness, what it runs across and its
//! place in the layout, in a `profiles` folder of the config folder.
//!
//! A profile is plain data. Applying one is a [`Command::SetLighting`] and a
//! [`Command::SetLayoutPosition`] per device it names that is here; a device it names that is
//! gone is kept in the file and reported. The files are untrusted: read capped, each value
//! checked through its type's own constructor, and a file with any value that is not one is
//! refused whole with why, never half read.

use std::path::{Path, PathBuf};

use aurion_core::{
    Brightness, Density, Direction, EffectKind, EffectParams, Lighting, RoomPoint, RunAcross, Size,
    Speed,
};
use aurion_proto::{Command, DeviceId, DeviceKind, DeviceList, MAX_DEVICES, Status, Target};
use toml::{Table, Value};

use crate::colour;
use crate::files::{self, from_word, word};
use crate::names::{self, NameError};

/// The folder of the config folder the profiles are kept in.
pub(crate) const FOLDER: &str = "profiles";
/// The most profiles read and kept.
pub(crate) const MAX_PROFILES: usize = 64;
/// The most bytes a profile file may have.
const MAX_BYTES: usize = 64 * 1024;

/// One device in a profile: where it sits and, when Aurion drives it, its lighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Saved {
    /// The device.
    pub(crate) device: DeviceId,
    /// Its place in the layout.
    pub(crate) place: RoomPoint,
    /// Its lighting; `None` for a device Aurion cannot drive.
    pub(crate) lighting: Option<Lighting>,
    /// What kind of device it was, so its lighting is never shown on another kind; `None` in
    /// a file written before kinds were saved, whose lighting is then not shown.
    pub(crate) kind: Option<DeviceKind>,
}

/// A named snapshot of the lighting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Profile {
    /// The name the chooser shows, kept to [`names::checked`].
    pub(crate) name: String,
    /// Each device it holds, at most [`MAX_DEVICES`], each once.
    pub(crate) devices: Vec<Saved>,
}

impl Profile {
    /// Returns the profile named `name` holding what `list` shows now.
    pub(crate) fn of(name: String, list: &DeviceList) -> Self {
        let devices = list
            .devices()
            .iter()
            .filter_map(|device| {
                Some(Saved {
                    device: device.id(),
                    place: device.place()?,
                    lighting: device.lighting(),
                    kind: Some(device.kind),
                })
            })
            .collect();
        Self { name, devices }
    }

    /// Returns the commands that show this profile on `list`, and the devices it names that
    /// `list` lacks. A device that is not ready to light, or is now another kind than the one
    /// saved, is only moved.
    pub(crate) fn commands(&self, list: &DeviceList) -> (Vec<Command>, Vec<DeviceId>) {
        let mut commands = Vec::with_capacity(self.devices.len().saturating_mul(2));
        let mut absent = Vec::new();
        for saved in &self.devices {
            let Some(device) = list.get(saved.device) else {
                absent.push(saved.device);
                continue;
            };
            let same_kind = saved.kind == Some(device.kind);
            if let (Some(lighting), Status::Ready, true) =
                (saved.lighting, device.status(), same_kind)
            {
                commands.push(Command::SetLighting {
                    target: Target::Device(saved.device),
                    lighting,
                });
            }
            commands.push(Command::SetLayoutPosition {
                device: saved.device,
                at: saved.place,
            });
        }
        (commands, absent)
    }

    /// Returns whether `list` shows something other than this profile on the devices both
    /// hold: a place, or the lighting of a device that is ready to light.
    pub(crate) fn differs(&self, list: &DeviceList) -> bool {
        self.devices.iter().any(|saved| {
            list.get(saved.device).is_some_and(|device| {
                let relit = match (saved.lighting, device.status()) {
                    (Some(lighting), Status::Ready) if saved.kind == Some(device.kind) => {
                        device.lighting() != Some(lighting)
                    }
                    (
                        Some(_) | None,
                        Status::Ready
                        | Status::NeedsSetup
                        | Status::Unsupported
                        | Status::Faulted(_),
                    ) => false,
                };
                device.place() != Some(saved.place) || relit
            })
        })
    }
}

/// Why a profile file was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ProfileError {
    /// The file is larger than [`MAX_BYTES`].
    #[error("larger than {MAX_BYTES} bytes")]
    TooLarge,
    /// The file is not UTF-8 text.
    #[error("not UTF-8 text")]
    NotUtf8,
    /// The file is not TOML, or lacks a string `name`.
    #[error("not a profile: {}", .0.escape_debug())]
    Parse(String),
    /// The name breaks the rules every name keeps.
    #[error(transparent)]
    Name(#[from] NameError),
    /// Another profile already has this name.
    #[error("a profile named `{}` already exists", .0.escape_debug())]
    DuplicateName(String),
    /// The file holds more devices than a list may.
    #[error("more than {MAX_DEVICES} devices")]
    TooManyDevices,
    /// The file names one device twice.
    #[error("device {0} appears more than once")]
    DuplicateDevice(u32),
    /// A device's value is missing or not one its field takes.
    #[error("device entry {entry}: `{field}` is missing or not a value it takes")]
    Value {
        /// The device entry, counted from 1.
        entry: usize,
        /// The field.
        field: &'static str,
    },
}

/// Returns the profile a file's `bytes` describe, refusing a name one of `taken` already has.
///
/// # Errors
///
/// A [`ProfileError`] naming the first cause the file is refused for.
pub(crate) fn parse(bytes: &[u8], taken: &[&str]) -> Result<Profile, ProfileError> {
    if bytes.len() > MAX_BYTES {
        return Err(ProfileError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ProfileError::NotUtf8)?;
    let table: Table = text
        .parse()
        .map_err(|error: toml::de::Error| ProfileError::Parse(error.message().to_owned()))?;
    let name = table
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| ProfileError::Parse("no string `name`".to_owned()))?;
    let name = names::checked(name)?;
    if taken.iter().any(|other| other.eq_ignore_ascii_case(name)) {
        return Err(ProfileError::DuplicateName(name.to_owned()));
    }
    let entries = match table.get("device") {
        None => &Vec::new(),
        Some(Value::Array(entries)) => entries,
        Some(_) => return Err(ProfileError::Parse("`device` is not a list".to_owned())),
    };
    if entries.len() > MAX_DEVICES {
        return Err(ProfileError::TooManyDevices);
    }
    let mut devices: Vec<Saved> = Vec::with_capacity(entries.len());
    for (at, entry) in entries.iter().enumerate() {
        let saved = device(at.saturating_add(1), entry)?;
        if devices.iter().any(|seen| seen.device == saved.device) {
            return Err(ProfileError::DuplicateDevice(saved.device.get()));
        }
        devices.push(saved);
    }
    Ok(Profile {
        name: name.to_owned(),
        devices,
    })
}

/// Returns device entry number `entry`, the table `value`.
///
/// # Errors
///
/// [`ProfileError::Value`] naming the first field that is missing or not a value it takes.
fn device(entry: usize, value: &Value) -> Result<Saved, ProfileError> {
    let bad = |field: &'static str| ProfileError::Value { entry, field };
    let table = value.as_table().ok_or_else(|| bad("device"))?;
    let whole = |field: &'static str| table.get(field).and_then(Value::as_integer);
    let id = whole("id")
        .and_then(|id| u32::try_from(id).ok())
        .ok_or_else(|| bad("id"))?;
    let coordinate = |field: &'static str| {
        whole(field)
            .and_then(|whole| i32::try_from(whole).ok())
            .ok_or_else(|| bad(field))
    };
    let place = RoomPoint::new(coordinate("x")?, coordinate("y")?);
    let lighting = match table.get("effect") {
        None => None,
        Some(_) => Some(lighting(table).map_err(bad)?),
    };
    let kind = table
        .get("kind")
        .map(|said| {
            said.as_str()
                .and_then(from_word::<DeviceKind>)
                .ok_or_else(|| bad("kind"))
        })
        .transpose()?;
    Ok(Saved {
        device: DeviceId::new(id),
        place,
        lighting,
        kind,
    })
}

/// Returns the lighting a device's `table` holds: its effect, then each parameter, the
/// brightness and the run, each through its own type's check; a part left out starts at the
/// effect's default.
///
/// # Errors
///
/// The name of the first field that is not a value it takes.
fn lighting(table: &Table) -> Result<Lighting, &'static str> {
    let text = |field: &'static str| table.get(field).map(|value| value.as_str().ok_or(field));
    let step = |field: &'static str| {
        table.get(field).map(|value| {
            value
                .as_integer()
                .and_then(|step| u8::try_from(step).ok())
                .ok_or(field)
        })
    };
    let effect = text("effect")
        .transpose()?
        .and_then(from_word::<EffectKind>)
        .ok_or("effect")?;
    let mut lit = Lighting::of(effect);
    let params: &mut EffectParams = &mut lit.params;
    if let Some(hex) = text("colour").transpose()? {
        params.colour = colour::from_hex(hex).ok_or("colour")?;
    }
    if let Some(hex) = text("colour2").transpose()? {
        params.colour2 = colour::from_hex(hex).ok_or("colour2")?;
    }
    if let Some(speed) = step("speed").transpose()? {
        params.speed = Speed::new(speed).map_err(|_| "speed")?;
    }
    if let Some(size) = step("size").transpose()? {
        params.size = Size::new(size).map_err(|_| "size")?;
    }
    if let Some(density) = step("density").transpose()? {
        params.density = Density::new(density).map_err(|_| "density")?;
    }
    if let Some(direction) = text("direction").transpose()? {
        params.direction = from_word::<Direction>(direction).ok_or("direction")?;
    }
    if let Some(level) = step("brightness").transpose()? {
        lit.brightness = Brightness::new(level).ok_or("brightness")?;
    }
    if let Some(run) = text("run").transpose()? {
        lit.run = from_word::<RunAcross>(run).ok_or("run")?;
    }
    Ok(lit)
}

/// Returns `profile` as its file's text.
///
/// # Errors
///
/// The TOML writer's error, which a table of plain values does not give.
pub(crate) fn to_toml(profile: &Profile) -> Result<String, toml::ser::Error> {
    let entries = profile
        .devices
        .iter()
        .map(|saved| {
            let mut table = Table::new();
            table.insert("id".to_owned(), Value::Integer(saved.device.get().into()));
            table.insert("x".to_owned(), Value::Integer(saved.place.x.into()));
            table.insert("y".to_owned(), Value::Integer(saved.place.y.into()));
            if let Some(kind) = saved.kind {
                table.insert("kind".to_owned(), word(kind).into());
            }
            if let Some(lit) = saved.lighting {
                let params = lit.params;
                let pairs: [(&str, Value); 9] = [
                    ("effect", word(lit.effect).into()),
                    ("colour", colour::to_hex(params.colour).into()),
                    ("colour2", colour::to_hex(params.colour2).into()),
                    ("speed", Value::Integer(params.speed.get().into())),
                    ("direction", word(params.direction).into()),
                    ("size", Value::Integer(params.size.get().into())),
                    ("density", Value::Integer(params.density.get().into())),
                    (
                        "brightness",
                        Value::Integer(lit.brightness.percent().into()),
                    ),
                    ("run", word(lit.run).into()),
                ];
                for (key, value) in pairs {
                    table.insert(key.to_owned(), value);
                }
            }
            Value::Table(table)
        })
        .collect();
    let mut table = Table::new();
    table.insert("name".to_owned(), profile.name.clone().into());
    table.insert("device".to_owned(), Value::Array(entries));
    toml::to_string(&table)
}

/// A profile's place among those on offer, which only [`Shelf`] hands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ProfileId(usize);

/// Why a change to the profiles was refused; a refused change writes nothing.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ShelfError {
    /// The name breaks the rules every name keeps.
    #[error(transparent)]
    Name(#[from] NameError),
    /// Another profile already has this name.
    #[error("a profile named `{}` already exists", .0.escape_debug())]
    Taken(String),
    /// There are already [`MAX_PROFILES`] profiles.
    #[error("there are already {MAX_PROFILES} profiles")]
    Full,
    /// There is no config folder to keep profiles in.
    #[error("there is no folder to keep profiles in")]
    NoFolder,
    /// The profile is no longer on offer.
    #[error("that profile is gone")]
    Gone,
    /// The file could not be written or removed.
    #[error("the file could not be saved: {0}")]
    Io(#[from] std::io::Error),
}

/// The profiles on offer, each with its file, and the one shown.
#[derive(Debug, Default)]
pub(crate) struct Shelf {
    /// The folder they are kept in, or `None` when there is none and nothing is kept.
    dir: Option<PathBuf>,
    /// Each profile with its file, in name order of the files.
    items: Vec<(PathBuf, Profile)>,
    /// The profile last applied or saved.
    pub(crate) active: Option<ProfileId>,
}

impl Shelf {
    /// Returns the profiles in the config folder `config`'s [`FOLDER`], and each file or
    /// folder problem skipped with why; with no config folder, none.
    pub(crate) fn load(config: Option<&Path>) -> (Self, Vec<(PathBuf, String)>) {
        let Some(dir) = config.map(|config| config.join(FOLDER)) else {
            return (Self::default(), Vec::new());
        };
        let (paths, listing) = files::toml_files(&dir, MAX_PROFILES);
        let mut refused: Vec<(PathBuf, String)> = listing
            .into_iter()
            .map(|(path, error)| (path, error.to_string()))
            .collect();
        let mut items: Vec<(PathBuf, Profile)> = Vec::with_capacity(paths.len());
        for path in paths {
            let taken: Vec<&str> = items.iter().map(|(_, each)| each.name.as_str()).collect();
            let read = files::read_capped(&path, MAX_BYTES).map_err(|error| error.to_string());
            match read.and_then(|bytes| parse(&bytes, &taken).map_err(|error| error.to_string())) {
                Ok(profile) => items.push((path, profile)),
                Err(error) => refused.push((path, error)),
            }
        }
        let shelf = Self {
            dir: Some(dir),
            items,
            active: None,
        };
        (shelf, refused)
    }

    /// Returns every profile with its id, in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (ProfileId, &Profile)> {
        self.items
            .iter()
            .enumerate()
            .map(|(at, (_, profile))| (ProfileId(at), profile))
    }

    /// Returns profile `id`, if it is on offer.
    pub(crate) fn get(&self, id: ProfileId) -> Option<&Profile> {
        self.items.get(id.0).map(|(_, profile)| profile)
    }

    /// Returns the id of the profile named `name`, ignoring case.
    pub(crate) fn named(&self, name: &str) -> Option<ProfileId> {
        self.iter()
            .find(|(_, profile)| profile.name.eq_ignore_ascii_case(name))
            .map(|(id, _)| id)
    }

    /// Returns `name` checked and free for a profile other than `except`.
    ///
    /// # Errors
    ///
    /// [`ShelfError::Name`] or [`ShelfError::Taken`].
    fn free_name<'a>(
        &self,
        name: &'a str,
        except: Option<ProfileId>,
    ) -> Result<&'a str, ShelfError> {
        let name = names::checked(name)?;
        match self.named(name) {
            Some(id) if Some(id) != except => Err(ShelfError::Taken(name.to_owned())),
            Some(_) | None => Ok(name),
        }
    }

    /// Returns a file for a new profile: the first `profile-N.toml` neither on disk nor held.
    ///
    /// # Errors
    ///
    /// [`ShelfError::NoFolder`] without a folder, and [`ShelfError::Full`] when every name up
    /// to the cap is taken.
    fn new_file(&self) -> Result<PathBuf, ShelfError> {
        let dir = self.dir.as_ref().ok_or(ShelfError::NoFolder)?;
        (1..=MAX_PROFILES.saturating_mul(2))
            .map(|n| dir.join(format!("profile-{n}.toml")))
            .find(|path| !path.exists() && self.items.iter().all(|(held, _)| held != path))
            .ok_or(ShelfError::Full)
    }

    /// Writes `profile` to `path` and keeps it as profile `id`, or as a new one at the end.
    ///
    /// # Errors
    ///
    /// [`ShelfError::Io`] when the file cannot be written; nothing is kept then.
    fn keep(
        &mut self,
        (path, profile): (PathBuf, Profile),
        id: Option<ProfileId>,
    ) -> Result<ProfileId, ShelfError> {
        let text = to_toml(&profile).map_err(|error| std::io::Error::other(error.to_string()))?;
        files::write_atomic(&path, text.as_bytes())?;
        let slot = id.and_then(|id| self.items.get_mut(id.0).map(|slot| (id, slot)));
        let kept = if let Some((at, slot)) = slot {
            *slot = (path, profile);
            at
        } else {
            self.items.push((path, profile));
            ProfileId(self.items.len().saturating_sub(1))
        };
        self.active = Some(kept);
        Ok(kept)
    }

    /// Saves what `list` shows as a new profile named `name`, and makes it the one shown.
    ///
    /// # Errors
    ///
    /// [`ShelfError::Name`], [`ShelfError::Taken`], [`ShelfError::Full`],
    /// [`ShelfError::NoFolder`] or [`ShelfError::Io`].
    pub(crate) fn save_as(
        &mut self,
        name: &str,
        list: &DeviceList,
    ) -> Result<ProfileId, ShelfError> {
        let name = self.free_name(name, None)?.to_owned();
        if self.items.len() >= MAX_PROFILES {
            return Err(ShelfError::Full);
        }
        let path = self.new_file()?;
        self.keep((path, Profile::of(name, list)), None)
    }

    /// Saves what `list` shows over profile `id`.
    ///
    /// # Errors
    ///
    /// [`ShelfError::Gone`] or [`ShelfError::Io`].
    pub(crate) fn save(
        &mut self,
        id: ProfileId,
        list: &DeviceList,
    ) -> Result<ProfileId, ShelfError> {
        let (path, old) = self.items.get(id.0).ok_or(ShelfError::Gone)?;
        let profile = Profile::of(old.name.clone(), list);
        self.keep((path.clone(), profile), Some(id))
    }

    /// Renames profile `id` to `name`.
    ///
    /// # Errors
    ///
    /// [`ShelfError::Gone`], [`ShelfError::Name`], [`ShelfError::Taken`] or [`ShelfError::Io`].
    pub(crate) fn rename(&mut self, id: ProfileId, name: &str) -> Result<ProfileId, ShelfError> {
        let name = self.free_name(name, Some(id))?.to_owned();
        let (path, old) = self.items.get(id.0).ok_or(ShelfError::Gone)?;
        let profile = Profile {
            name,
            devices: old.devices.clone(),
        };
        self.keep((path.clone(), profile), Some(id))
    }

    /// Copies profile `id` under the first free name of `<name> copy`, `<name> copy 2` and so
    /// on, cut to fit the name rules.
    ///
    /// # Errors
    ///
    /// [`ShelfError::Gone`], [`ShelfError::Full`], [`ShelfError::NoFolder`] or
    /// [`ShelfError::Io`].
    pub(crate) fn duplicate(&mut self, id: ProfileId) -> Result<ProfileId, ShelfError> {
        let old = self.get(id).ok_or(ShelfError::Gone)?.clone();
        if self.items.len() >= MAX_PROFILES {
            return Err(ShelfError::Full);
        }
        let name = (1..=MAX_PROFILES)
            .map(|n| {
                let tail = if n == 1 {
                    " copy".to_owned()
                } else {
                    format!(" copy {n}")
                };
                let room = names::MAX_NAME_CHARS.saturating_sub(tail.len());
                let head: String = old.name.chars().take(room).collect();
                format!("{}{tail}", head.trim_end())
            })
            .find(|name| self.free_name(name, None).is_ok())
            .ok_or(ShelfError::Full)?;
        let path = self.new_file()?;
        self.keep((path, Profile { name, ..old }), None)
    }

    /// Deletes profile `id` and its file.
    ///
    /// # Errors
    ///
    /// [`ShelfError::Gone`] or [`ShelfError::Io`] when the file cannot be removed; the profile
    /// is kept then.
    pub(crate) fn delete(&mut self, id: ProfileId) -> Result<(), ShelfError> {
        let (path, _) = self.items.get(id.0).ok_or(ShelfError::Gone)?;
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        self.items.remove(id.0);
        self.active = match self.active {
            Some(active) if active == id => None,
            Some(active) if active.0 > id.0 => Some(ProfileId(active.0.saturating_sub(1))),
            other => other,
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::scratch;
    use aurion_core::Rgb8;
    use aurion_proto::LedCount;

    /// The sample hub, ready to light.
    const HUB: DeviceId = DeviceId::new(1);
    /// The sample board, which needs its LED counts.
    const BOARD: DeviceId = DeviceId::new(2);

    /// Returns a lighting whose every part differs from its effect's defaults.
    ///
    /// # Panics
    ///
    /// Never: every step is in range.
    fn evening() -> Lighting {
        Lighting {
            effect: EffectKind::Comet,
            params: EffectParams {
                colour: Rgb8::new(200, 30, 90),
                colour2: Rgb8::new(10, 220, 40),
                speed: Speed::new(9).unwrap(),
                direction: Direction::Backward,
                size: Size::new(2).unwrap(),
                density: Density::new(7).unwrap(),
            },
            brightness: Brightness::new(35).unwrap(),
            run: RunAcross::WholeLayout,
        }
    }

    /// Returns a profile of the hub in [`evening`] at 40, 50 and a device that is not here.
    fn profile() -> Profile {
        Profile {
            name: "Evening".to_owned(),
            devices: vec![
                Saved {
                    device: HUB,
                    place: RoomPoint::new(40, 50),
                    lighting: Some(evening()),
                    kind: Some(DeviceKind::FanHub),
                },
                Saved {
                    device: DeviceId::new(9),
                    place: RoomPoint::new(0, 0),
                    lighting: None,
                    kind: None,
                },
            ],
        }
    }

    /// Checks that a profile written and read back is the same.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn profiles_round_trip() {
        let text = to_toml(&profile()).unwrap();
        assert_eq!(parse(text.as_bytes(), &[]), Ok(profile()));
        let samples = crate::sample::devices().unwrap();
        let now = Profile::of("Now".to_owned(), &samples);
        let read = parse(to_toml(&now).unwrap().as_bytes(), &["Evening"]);
        assert_eq!(read, Ok(now));
    }

    /// Checks each kind of refused file, one input per cause.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn hostile_profiles_are_refused() {
        let parse = |text: &str| parse(text.as_bytes(), &["Taken"]);
        let one = |fields: &str| parse(&format!("name = \"A\"\n[[device]]\n{fields}\n"));
        assert_eq!(
            super::parse(&vec![b' '; MAX_BYTES + 1], &[]),
            Err(ProfileError::TooLarge)
        );
        assert_eq!(
            super::parse(b"name = \"\xff\"", &[]),
            Err(ProfileError::NotUtf8)
        );
        assert!(matches!(parse("name = "), Err(ProfileError::Parse(_))));
        assert!(matches!(parse("device = 3"), Err(ProfileError::Parse(_))));
        assert!(matches!(parse("name = 4"), Err(ProfileError::Parse(_))));
        assert_eq!(
            parse("name = \"\""),
            Err(ProfileError::Name(NameError::Empty))
        );
        assert_eq!(
            parse("name = \"taken\""),
            Err(ProfileError::DuplicateName("taken".to_owned()))
        );
        let many = "[[device]]\nid = 1\nx = 0\ny = 0\n".repeat(MAX_DEVICES + 1);
        assert_eq!(
            parse(&format!("name = \"A\"\n{many}")),
            Err(ProfileError::TooManyDevices)
        );
        let twice = "[[device]]\nid = 1\nx = 0\ny = 0\n".repeat(2);
        assert_eq!(
            parse(&format!("name = \"A\"\n{twice}")),
            Err(ProfileError::DuplicateDevice(1))
        );
        let value = |field| Err(ProfileError::Value { entry: 1, field });
        assert_eq!(one("id = -1\nx = 0\ny = 0"), value("id"));
        assert_eq!(one("id = 1\ny = 0"), value("x"));
        assert_eq!(one("id = 1\nx = 0\ny = 9999999999"), value("y"));
        let lit = |extra: &str| one(&format!("id = 1\nx = 0\ny = 0\neffect = \"wave\"\n{extra}"));
        assert_eq!(
            one("id = 1\nx = 0\ny = 0\neffect = \"glow\""),
            value("effect")
        );
        assert_eq!(lit("speed = 0"), value("speed"));
        assert_eq!(lit("speed = 300"), value("speed"));
        assert_eq!(lit("size = 11"), value("size"));
        assert_eq!(lit("density = -2"), value("density"));
        assert_eq!(lit("brightness = 101"), value("brightness"));
        assert_eq!(lit("colour = \"red\""), value("colour"));
        assert_eq!(lit("colour2 = 7"), value("colour2"));
        assert_eq!(lit("direction = \"up the wall\""), value("direction"));
        assert_eq!(lit("run = \"Whole layout\""), value("run"));
        assert!(lit("glow = 1").is_ok());
    }

    /// Checks applying: the hub gets its lighting and place, a device that needs setup is only
    /// moved, and a device that is gone is reported and kept in the profile.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn applying_skips_what_is_not_here() {
        let list = crate::sample::devices().unwrap();
        let mut both = profile();
        both.devices.push(Saved {
            device: BOARD,
            place: RoomPoint::new(300, 200),
            lighting: Some(evening()),
            kind: Some(DeviceKind::Motherboard),
        });
        let (commands, absent) = both.commands(&list);
        assert_eq!(absent, vec![DeviceId::new(9)]);
        assert_eq!(
            commands,
            vec![
                Command::SetLighting {
                    target: Target::Device(HUB),
                    lighting: evening()
                },
                Command::SetLayoutPosition {
                    device: HUB,
                    at: RoomPoint::new(40, 50)
                },
                Command::SetLayoutPosition {
                    device: BOARD,
                    at: RoomPoint::new(300, 200)
                },
            ]
        );
        assert_eq!(both.devices.len(), 3);
    }

    /// Checks that a device's saved lighting is never shown on another kind of device: the
    /// hub's lighting saved under the board's id, or with no kind saved, only moves it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn lighting_stays_with_its_kind() {
        let mut list = crate::sample::devices().unwrap();
        list.apply(&Command::SetStripCounts {
            device: BOARD,
            counts: vec![LedCount::clamped(10); 3],
        })
        .unwrap();
        let moved_only = |kind| Profile {
            name: "Mixed".to_owned(),
            devices: vec![Saved {
                device: BOARD,
                place: RoomPoint::new(10, 20),
                lighting: Some(evening()),
                kind,
            }],
        };
        let only_move = vec![Command::SetLayoutPosition {
            device: BOARD,
            at: RoomPoint::new(10, 20),
        }];
        assert_eq!(
            moved_only(Some(DeviceKind::FanHub)).commands(&list).0,
            only_move
        );
        assert_eq!(moved_only(None).commands(&list).0, only_move);
        let same = moved_only(Some(DeviceKind::Motherboard)).commands(&list).0;
        assert_eq!(same.len(), 2);
    }

    /// Checks the modified mark: a fresh snapshot does not differ, a changed lighting or place
    /// does, and a device the list lacks never does.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_changed_device_marks_the_profile_modified() {
        let mut list = crate::sample::devices().unwrap();
        let mut now = Profile::of("Now".to_owned(), &list);
        assert!(!now.differs(&list));
        now.devices.push(Saved {
            device: DeviceId::new(9),
            place: RoomPoint::new(1, 1),
            lighting: None,
            kind: None,
        });
        assert!(!now.differs(&list));
        let brighter = Command::SetBrightness {
            target: Target::Device(HUB),
            brightness: Brightness::new(10).unwrap(),
        };
        list.apply(&brighter).unwrap();
        assert!(now.differs(&list));
        let mut moved = crate::sample::devices().unwrap();
        let at = RoomPoint::new(333, 222);
        moved
            .apply(&Command::SetLayoutPosition { device: BOARD, at })
            .unwrap();
        assert!(Profile::of("Now".to_owned(), &list).differs(&moved));
    }

    /// Checks the store: save as, a taken name refused, rename, duplicate, delete, and the
    /// files read back in the next run.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_shelf_keeps_profiles_as_files() {
        let dir = scratch("profiles-shelf");
        let list = crate::sample::devices().unwrap();
        let (mut shelf, first_skipped) = Shelf::load(Some(&dir));
        assert_eq!(first_skipped, Vec::new());
        let first = shelf.save_as(" Day ", &list).unwrap();
        assert!(matches!(
            shelf.save_as("DAY", &list),
            Err(ShelfError::Taken(_))
        ));
        assert!(matches!(
            shelf.save_as("", &list),
            Err(ShelfError::Name(NameError::Empty))
        ));
        let copy = shelf.duplicate(first).unwrap();
        assert_eq!(
            shelf.get(copy).map(|each| each.name.as_str()),
            Some("Day copy")
        );
        let again = shelf.duplicate(first).unwrap();
        assert_eq!(
            shelf.get(again).map(|each| each.name.as_str()),
            Some("Day copy 2")
        );
        shelf.rename(first, "Night").unwrap();
        assert!(shelf.rename(copy, "night").is_err());
        shelf.delete(copy).unwrap();
        assert_eq!(shelf.active, Some(first));
        shelf.save(ProfileId(1), &list).unwrap();
        shelf.delete(first).unwrap();
        assert_eq!(shelf.active, Some(ProfileId(0)));
        shelf.rename(ProfileId(0), "Day copy 2").unwrap();
        shelf.save_as("Night", &list).unwrap();
        let (read, read_skipped) = Shelf::load(Some(&dir));
        assert_eq!(read_skipped, Vec::new());
        let names: Vec<&str> = read.iter().map(|(_, each)| each.name.as_str()).collect();
        assert_eq!(names, ["Night", "Day copy 2"]);
        std::fs::write(dir.join(FOLDER).join("bad.toml"), "name = \"Night\"").unwrap();
        let (_, bad_skipped) = Shelf::load(Some(&dir));
        assert_eq!(bad_skipped.len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Checks the cap: a shelf with as many profiles as it holds refuses another.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_shelf_holds_at_most_its_cap() {
        let dir = scratch("profiles-cap");
        let list = DeviceList::default();
        let (mut shelf, _) = Shelf::load(Some(&dir));
        for n in 0..MAX_PROFILES {
            shelf.save_as(&format!("P{n}"), &list).unwrap();
        }
        assert!(matches!(
            shelf.save_as("One more", &list),
            Err(ShelfError::Full)
        ));
        let (_, none) = Shelf::load(None);
        assert_eq!(none.len(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
