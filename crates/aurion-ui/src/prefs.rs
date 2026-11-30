//! The UI preferences kept between runs: the theme, the docks, LED animation, the page shown,
//! and where the window was.
//!
//! They live in one TOML file in the per-user config folder. The file is untrusted: it is read
//! capped, every value is checked and held to its range, and a value that is not one is left at
//! its default, so a hand-edited or damaged file never stops the app. A file that cannot be read
//! as TOML at all gives the defaults and one line on stderr. The app writes it whole, through a
//! file beside it, [`WRITE_DELAY`] after the last change, so dragging a dock edge writes once.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use aurion_core::EffectKind;
use aurion_proto::DeviceId;
use gpui_kit::{Bounds, Context, Pixels, Task, Window, WindowBounds, point, px, size};
use strum::{IntoStaticStr, VariantArray};
use toml::{Table, Value};

use crate::app::{Choice, Dock, Lights, Motion, RightTab, Shown};
use crate::files::{self, FileError, Settled, Ticket, Tickets, Written, from_word, word};
use crate::material::{Material, Transparency};
use crate::model::Pick;
use crate::names;
use crate::nav::Nav;
use crate::pages::layout::units;
use crate::palette::SYSTEM;
use crate::panel::Panel;
use crate::theme;
use crate::workspace::{Doc, Row, Spot, page_of};

/// The preference file's name in the config folder.
pub(crate) const FILE: &str = "preferences.toml";
/// The most bytes the preference file may have.
const MAX_BYTES: usize = 64 * 1024;
/// The most characters of a theme name kept, past the longest a theme may have.
const MAX_THEME_CHARS: usize = 64;
/// How long after the last change the file is written.
pub(crate) const WRITE_DELAY: Duration = Duration::from_millis(500);
/// The largest window side kept, in pixels.
const MAX_WINDOW: i16 = 16_384;
/// How much of a window's titlebar must lie on a display for it to reopen there, in pixels.
const VISIBLE: (f32, f32) = (64., 16.);

/// Whether the window was maximised.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum WindowState {
    /// At its own size and place.
    Windowed,
    /// Filling its display; the bounds are where it goes back to.
    Maximised,
}

/// Where the window was, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowPlace {
    /// Its bounds, or its bounds when restored from maximised.
    pub(crate) bounds: Bounds<Pixels>,
    /// Whether it was maximised.
    pub(crate) state: WindowState,
}

impl WindowPlace {
    /// Returns the bounds GPUI opens the window with.
    pub(crate) const fn window_bounds(self) -> WindowBounds {
        match self.state {
            WindowState::Windowed => WindowBounds::Windowed(self.bounds),
            WindowState::Maximised => WindowBounds::Maximized(self.bounds),
        }
    }
}

/// The preferences, every value already checked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Prefs {
    /// The theme's name, or [`SYSTEM`]; checked against the themes when applied.
    pub(crate) theme: String,
    /// How often the previews repaint.
    pub(crate) motion: Motion,
    /// What shows behind the window.
    pub(crate) material: Material,
    /// How much of it shows through.
    pub(crate) transparency: Transparency,
    /// The left dock.
    pub(crate) left: Dock,
    /// The right dock.
    pub(crate) right: Dock,
    /// The right dock's tab.
    pub(crate) right_tab: RightTab,
    /// Where the user was; checked against the devices when applied. The navigation's
    /// highlight follows from its page, so it is not kept.
    pub(crate) page: Spot,
    /// Where the window was; checked against the displays when the window opens.
    pub(crate) window: Option<WindowPlace>,
    /// The name of the profile shown; applied again at start when it is still on offer.
    pub(crate) profile: Option<String>,
}

/// Returns a dock open at the opening width of `(width, least, most)`.
fn open_dock((width, _, _): (f32, f32, f32)) -> Dock {
    Dock {
        shown: Shown::Open,
        width: px(width),
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: "Dark".to_owned(),
            motion: Motion::Full,
            material: Material::Blurred,
            transparency: Transparency::Default,
            left: open_dock(theme::LEFT_DOCK),
            right: open_dock(theme::RIGHT_DOCK),
            right_tab: RightTab::Lighting,
            page: Spot::new(Doc::Lights, Pick::All),
            window: None,
            profile: None,
        }
    }
}

/// Why the preference file was not used.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PrefsError {
    /// The file could not be read.
    #[error(transparent)]
    File(#[from] FileError),
    /// The file is larger than [`MAX_BYTES`].
    #[error("larger than {MAX_BYTES} bytes")]
    TooLarge,
    /// The file is not UTF-8 text.
    #[error("not UTF-8 text")]
    NotUtf8,
    /// The file is not TOML.
    #[error("not TOML: {}", .0.escape_debug())]
    Parse(String),
}

/// Returns the per-user config folder from the environment variables `var` reads.
///
/// That is `%APPDATA%\Aurion`, else `$XDG_CONFIG_HOME/aurion`, else `$HOME/.config/aurion`; a
/// variable that is not an absolute path is passed over, and `None` when none is set.
pub(crate) fn config_dir(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let absolute = |name: &str| {
        var(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute("APPDATA")
        .map(|dir| dir.join("Aurion"))
        .or_else(|| absolute("XDG_CONFIG_HOME").map(|dir| dir.join("aurion")))
        .or_else(|| absolute("HOME").map(|dir| dir.join(".config").join("aurion")))
}

/// Returns the preferences in `dir`'s file: the defaults when there is none, and the defaults
/// with why when it could not be used.
pub(crate) fn load(dir: &Path) -> (Prefs, Option<PrefsError>) {
    let read = files::read_capped(&dir.join(FILE), MAX_BYTES);
    match read {
        Err(FileError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            (Prefs::default(), None)
        }
        Err(error) => (Prefs::default(), Some(error.into())),
        Ok(bytes) => match parse(&bytes) {
            Ok(prefs) => (prefs, None),
            Err(error) => (Prefs::default(), Some(error)),
        },
    }
}

/// Returns the preferences a file's `bytes` hold, each value checked.
///
/// # Errors
///
/// [`PrefsError::TooLarge`], [`PrefsError::NotUtf8`] or [`PrefsError::Parse`] when the file
/// cannot be read as TOML at all; a value that is not one leaves its default instead.
pub(crate) fn parse(bytes: &[u8]) -> Result<Prefs, PrefsError> {
    if bytes.len() > MAX_BYTES {
        return Err(PrefsError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| PrefsError::NotUtf8)?;
    let table: Table = text
        .parse()
        .map_err(|error: toml::de::Error| PrefsError::Parse(error.message().to_owned()))?;
    let defaults = Prefs::default();
    Ok(Prefs {
        theme: text_of(&table, "theme")
            .filter(|name| name.chars().count() <= MAX_THEME_CHARS)
            .map_or(defaults.theme, str::to_owned),
        motion: word_of(&table, "motion").unwrap_or(defaults.motion),
        material: word_of(&table, "material").unwrap_or(defaults.material),
        transparency: word_of(&table, "transparency").unwrap_or(defaults.transparency),
        left: dock(table.get("left"), theme::LEFT_DOCK, defaults.left),
        right: dock(table.get("right"), theme::RIGHT_DOCK, defaults.right),
        right_tab: word_of(&table, "right_tab").unwrap_or(defaults.right_tab),
        page: text_of(&table, "page")
            .and_then(doc_of)
            .unwrap_or(defaults.page),
        window: table.get("window").and_then(window_place),
        profile: text_of(&table, "profile")
            .and_then(|name| names::checked(name).ok())
            .map(str::to_owned),
    })
}

/// Returns the string at `key` of `table`.
fn text_of<'a>(table: &'a Table, key: &str) -> Option<&'a str> {
    table.get(key).and_then(Value::as_str)
}

/// Returns the value of `T` whose word is the string at `key` of `table`.
fn word_of<T>(table: &Table, key: &str) -> Option<T>
where
    T: VariantArray + Copy + Into<&'static str>,
{
    text_of(table, key).and_then(from_word)
}

/// Returns the whole number at `key` of `table` held to `low..=high`, as pixels.
fn pixels_of(table: &Table, key: &str, (low, high): (i16, i16)) -> Option<f32> {
    let whole = table.get(key)?.as_integer()?;
    let held = whole.clamp(i64::from(low), i64::from(high));
    i16::try_from(held).ok().map(f32::from)
}

/// Returns the pixels `value` as the nearest whole number, for writing.
fn whole(value: Pixels) -> i64 {
    i64::from(units(value))
}

/// Returns a dock from the table `value`, its width held to the `(opening, least, most)` of
/// `range`, each part that is not one left as in `fallback`.
fn dock(value: Option<&Value>, (_, least, most): (f32, f32, f32), fallback: Dock) -> Dock {
    let Some(table) = value.and_then(Value::as_table) else {
        return fallback;
    };
    let range = (whole(px(least)), whole(px(most)));
    let bounds = (
        i16::try_from(range.0).unwrap_or(0),
        i16::try_from(range.1).unwrap_or(0),
    );
    Dock {
        shown: word_of(table, "shown").unwrap_or(fallback.shown),
        width: pixels_of(table, "width", bounds).map_or(fallback.width, px),
    }
}

/// Returns where the window was from the table `value`: its size held between the smallest the
/// window may be and [`MAX_WINDOW`], or `None` when a part is missing.
fn window_place(value: &Value) -> Option<WindowPlace> {
    let table = value.as_table()?;
    let (min_width, min_height) = theme::WINDOW_MIN;
    let least = |side: f32| i16::try_from(whole(px(side))).unwrap_or(MAX_WINDOW);
    let reach = (i16::MIN, i16::MAX);
    let x = pixels_of(table, "x", reach)?;
    let y = pixels_of(table, "y", reach)?;
    let width = pixels_of(table, "width", (least(min_width), MAX_WINDOW))?;
    let height = pixels_of(table, "height", (least(min_height), MAX_WINDOW))?;
    Some(WindowPlace {
        bounds: Bounds::new(point(px(x), px(y)), size(px(width), px(height))),
        state: word_of(table, "state").unwrap_or(WindowState::Windowed),
    })
}

/// Returns `place` when at least [`VISIBLE`] of its titlebar lies on one of `displays`, so a
/// window saved on a display that has gone reopens where the system puts it.
pub(crate) fn on_screen(place: WindowPlace, displays: &[Bounds<Pixels>]) -> Option<WindowPlace> {
    let bar = Bounds::new(
        place.bounds.origin,
        size(place.bounds.size.width, theme::TITLEBAR),
    );
    let (wide, tall) = VISIBLE;
    displays
        .iter()
        .any(|display| {
            let seen = bar.intersect(display).size;
            f32::from(seen.width) >= wide && f32::from(seen.height) >= tall
        })
        .then_some(place)
}

/// Returns the word the file writes for where the user is, `spot`.
fn doc_word(spot: Spot) -> String {
    match spot.doc() {
        Doc::Lights => match spot.pick() {
            Pick::All => "all".to_owned(),
            Pick::Device(id) => format!("device:{}", id.get()),
        },
        Doc::Effects => "effects".to_owned(),
        Doc::Effect(effect) => format!("effect:{}", word(effect)),
        Doc::Layout => "layout".to_owned(),
    }
}

/// Returns where the user is as the file's word `text` names it, or `None` when it names
/// nowhere.
fn doc_of(text: &str) -> Option<Spot> {
    let page = |doc| Spot::new(doc, Pick::All);
    match text.split_once(':') {
        Some(("device", id)) if id.bytes().all(|byte| byte.is_ascii_digit()) => id
            .parse::<u32>()
            .ok()
            .map(|id| Spot::new(Doc::Lights, Pick::Device(DeviceId::new(id)))),
        Some(("effect", effect)) => from_word::<EffectKind>(effect).map(|e| page(Doc::Effect(e))),
        Some(_) => None,
        None => Nav::VARIANTS
            .iter()
            .map(|nav| page(page_of(*nav)))
            .find(|spot| doc_word(*spot) == text),
    }
}

/// The longest the close waits for a write of the preferences still running, so the write
/// it makes is the last to land; a write of a few hundred bytes takes far less.
const SETTLE: Duration = Duration::from_secs(2);

/// Returns `prefs` as the file's text.
///
/// # Errors
///
/// The TOML writer's error, which a table of plain values does not give.
pub(crate) fn to_toml(prefs: &Prefs) -> Result<String, toml::ser::Error> {
    let dock = |dock: Dock| {
        let mut table = Table::new();
        table.insert("width".to_owned(), Value::Integer(whole(dock.width)));
        table.insert("shown".to_owned(), word(dock.shown).into());
        Value::Table(table)
    };
    let mut table = Table::new();
    table.insert("theme".to_owned(), prefs.theme.clone().into());
    table.insert("motion".to_owned(), word(prefs.motion).into());
    table.insert("material".to_owned(), word(prefs.material).into());
    table.insert("transparency".to_owned(), word(prefs.transparency).into());
    table.insert("right_tab".to_owned(), word(prefs.right_tab).into());
    table.insert("page".to_owned(), doc_word(prefs.page).into());
    table.insert("left".to_owned(), dock(prefs.left));
    table.insert("right".to_owned(), dock(prefs.right));
    if let Some(name) = &prefs.profile {
        table.insert("profile".to_owned(), name.clone().into());
    }
    if let Some(place) = prefs.window {
        let mut window = Table::new();
        let origin = place.bounds.origin;
        let extent = place.bounds.size;
        for (key, value) in [
            ("x", origin.x),
            ("y", origin.y),
            ("width", extent.width),
            ("height", extent.height),
        ] {
            window.insert(key.to_owned(), Value::Integer(whole(value)));
        }
        window.insert("state".to_owned(), word(place.state).into());
        table.insert("window".to_owned(), Value::Table(window));
    }
    toml::to_string(&table)
}

/// Writes the preferences to their file once they stop changing.
#[derive(Debug, Default)]
pub(crate) struct Saver {
    /// The file, or `None` when there is no config folder and nothing is kept.
    path: Option<PathBuf>,
    /// The text last written, or due to be.
    written: Option<String>,
    /// The text due to be written.
    pending: Option<String>,
    /// The timer that writes the text due, dropped (and so cancelled) when a newer one starts.
    timer: Option<Task<()>>,
    /// The tickets of the writes, so a write still in flight never lands over a newer one.
    tickets: Tickets,
    /// Whether a write has failed, so the failure is reported once.
    failed: bool,
    /// The file as the user is shown it, the account's folders written as `%APPDATA%` or
    /// `%USERPROFILE%`.
    shown: String,
    /// How the last write went.
    outcome: Outcome,
    /// The text whose write failed, written again on the next change or when the window
    /// closes.
    unsaved: Option<String>,
    /// The preferences last compared, so a render that changed none of them neither writes
    /// nor serialises them.
    last: Option<Prefs>,
}

/// How the last write of the preferences went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Outcome {
    /// None has finished since the app started.
    #[default]
    NotWritten,
    /// It returned without an error.
    Saved,
    /// It failed, for this cause.
    Failed(String),
}

/// Whether the preferences are kept, as the settings window says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Saving<'a> {
    /// There is no config folder, so nothing is kept.
    Off,
    /// No write has finished since the app started.
    NotWritten,
    /// The last write returned without an error.
    Saved,
    /// The last write failed, for this cause.
    Failed(&'a str),
}

/// The environment variables whose folder a shown path names by the variable.
///
/// A path under the account's folders then does not show the Windows account's name; each
/// comes with how it is written. A path elsewhere, such as one given with `--config-dir`, is
/// shown as given.
const SHOWN_AS: [(&str, &str); 3] = [
    ("APPDATA", "%APPDATA%"),
    ("USERPROFILE", "%USERPROFILE%"),
    ("HOME", "~"),
];

/// Returns `path` as the user is shown it.
///
/// Under a folder [`SHOWN_AS`] names, it is written by that name, as the environment
/// variables `var` reads say; else as it is. A variable that is empty, relative or a drive's
/// or the file system's root names no folder, since every path would be under it.
pub(crate) fn shown_path(path: &Path, var: impl Fn(&str) -> Option<OsString>) -> String {
    SHOWN_AS
        .iter()
        .find_map(|(name, written)| {
            let base = PathBuf::from(var(name)?);
            if !base.is_absolute() || base.parent().is_none() {
                return None;
            }
            let rest = path.strip_prefix(&base).ok()?;
            Some(format!(
                "{written}{}{}",
                std::path::MAIN_SEPARATOR,
                rest.display()
            ))
        })
        .unwrap_or_else(|| path.display().to_string())
}

impl Saver {
    /// Returns a saver writing the preference file of the config folder `dir`, or nothing
    /// without one.
    pub(crate) fn new(dir: Option<&Path>) -> Self {
        let path = dir.map(|dir| dir.join(FILE));
        Self {
            shown: path.as_deref().map_or_else(String::new, |path| {
                shown_path(path, |name| std::env::var_os(name))
            }),
            path,
            ..Self::default()
        }
    }

    /// Returns the preference file as the user is shown it, or `None` when nothing is kept.
    pub(crate) fn shown(&self) -> Option<&str> {
        self.path.as_ref().map(|_| self.shown.as_str())
    }

    /// Returns whether the preferences are kept: off, not written yet (also while a change
    /// waits to be written), saved, or failing.
    pub(crate) fn saving(&self) -> Saving<'_> {
        match (&self.path, &self.outcome) {
            (None, _) => Saving::Off,
            (Some(_), Outcome::Saved | Outcome::NotWritten) if self.pending.is_some() => {
                Saving::NotWritten
            }
            (Some(_), Outcome::NotWritten) => Saving::NotWritten,
            (Some(_), Outcome::Saved) => Saving::Saved,
            (Some(_), Outcome::Failed(cause)) => Saving::Failed(cause),
        }
    }
}

impl Lights {
    /// Returns the preferences the app shows now, the main window where it was last drawn.
    pub(crate) fn prefs(&self) -> Prefs {
        let theme = match self.choice {
            Choice::System => SYSTEM.to_owned(),
            Choice::Theme(id) => self
                .themes
                .get(id)
                .map_or_else(|| Prefs::default().theme, |theme| theme.name.to_string()),
        };
        Prefs {
            theme,
            motion: self.motion,
            material: self.material,
            transparency: self.transparency,
            left: self.left.dock(),
            right: self.right.dock(),
            right_tab: self.right_tab,
            page: Spot::new(self.doc, self.row.pick()),
            window: self.place,
            profile: self
                .shelf
                .active
                .and_then(|id| self.shelf.get(id))
                .map(|profile| profile.name.clone()),
        }
    }

    /// Shows what `prefs` keep: the theme, the docks, LED animation and the page; a page whose
    /// device is gone gives All lights, and a theme no longer on offer is reported and left at
    /// the default.
    pub(crate) fn restore(
        &mut self,
        prefs: &Prefs,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.choice = if prefs.theme.eq_ignore_ascii_case(SYSTEM) {
            Choice::System
        } else if let Some(id) = self.themes.named(&prefs.theme) {
            Choice::Theme(id)
        } else {
            let name = prefs.theme.escape_debug();
            crate::report(&format!(
                "preferences: no theme named \"{name}\"; using Dark"
            ));
            self.choice
        };
        self.motion = prefs.motion;
        self.material = prefs.material;
        self.transparency = prefs.transparency;
        let length = self.dock_length();
        self.left = Panel::settled(prefs.left, length);
        self.right = Panel::settled(prefs.right, length);
        self.right_tab = prefs.right_tab;

        if let Some(id) = prefs
            .profile
            .as_deref()
            .and_then(|name| self.shelf.named(name))
        {
            self.pick_profile(id, window, cx);
        }
        let kept = match prefs.page.pick() {
            Pick::Device(id) => self.model.read(cx).get(id).map(|_| Row::Device(id)),
            Pick::All => Some(Row::All),
        };
        self.select(kept.unwrap_or(Row::All), window, cx);
        if kept.is_some() {
            self.doc = prefs.page.doc();
        }
    }

    /// Notes where the main `window` is now, which the preferences keep.
    pub(crate) fn place_window(&mut self, window: &Window) {
        let (bounds, state) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, WindowState::Windowed),
            WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => {
                (bounds, WindowState::Maximised)
            }
        };
        self.place = Some(WindowPlace { bounds, state });
    }

    /// Schedules the preferences to be written [`WRITE_DELAY`] from now when they differ from
    /// what was last written; a later change before then takes the earlier one's place. Either
    /// window's render calls it, so a change made in the settings window is kept too.
    pub(crate) fn keep_prefs(&mut self, cx: &Context<'_, Self>) {
        let Some((path, text, ticket)) = self.saver.queue(self.prefs()) else {
            return;
        };
        let task = cx.spawn(async move |this, app| {
            app.background_executor().timer(WRITE_DELAY).await;
            let due = text.clone();
            let written = app
                .background_executor()
                .spawn(async move { files::write_newest(&path, due.as_bytes(), &ticket) })
                .await;
            this.update(app, |this, view| {
                if this.saver.pending.as_ref() == Some(&text) {
                    this.saver.pending = None;
                    this.saver.wrote(written, text);
                }
                view.notify();
            })
            .unwrap_or_default();
        });
        self.saver.timer = Some(task);
    }

    /// Writes the preferences as they are now, or those whose write failed, at once, as the
    /// app closes: a change no render has queued yet is written too.
    pub(crate) fn flush_prefs(&mut self) {
        self.saver.queue(self.prefs());
        self.saver.flush();
    }
}

impl Saver {
    /// Queues `prefs` to be written when they differ from those last written, and returns
    /// the file and the text to write; `None` when nothing is kept or nothing changed.
    fn queue(&mut self, prefs: Prefs) -> Option<(PathBuf, String, Ticket)> {
        let path = self.path.clone()?;
        if self.last.as_ref() == Some(&prefs) {
            return None;
        }
        let text = to_toml(&prefs).ok()?;
        self.last = Some(prefs);
        if self.written.as_ref() == Some(&text) {
            return None;
        }
        self.written = Some(text.clone());
        self.pending = Some(text.clone());
        Some((path, text, self.tickets.issue()))
    }

    /// Writes the text due, or the text whose write failed, at once, cancelling the timer.
    fn flush(&mut self) {
        self.timer = None;
        let due = self.pending.take();
        let (Some(path), Some(text)) = (self.path.clone(), due.or_else(|| self.unsaved.take()))
        else {
            return;
        };
        let ticket = self.tickets.issue();
        if self.tickets.settle(SETTLE) == Settled::TimedOut {
            crate::report(&"an earlier write of the preferences was still running at close");
        }
        let written = files::write_newest(&path, text.as_bytes(), &ticket);
        self.wrote(written, text);
    }

    /// Records how the write of `text` went, so the settings window says it: saved, or failed
    /// with `text` kept to write again on the next change or on close; and reports the first
    /// write that failed, once.
    fn wrote(&mut self, written: std::io::Result<Written>, text: String) {
        match written {
            Ok(Written::Superseded) => {}
            Ok(Written::Done) => {
                self.outcome = Outcome::Saved;
                self.unsaved = None;
            }
            Err(error) => {
                if !self.failed {
                    self.failed = true;
                    crate::report(&format!("preferences could not be saved: {error}"));
                }
                self.outcome = Outcome::Failed(error.to_string());
                self.unsaved = Some(text);
                self.written = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::scratch;

    /// Returns preferences that differ from the defaults in every value.
    fn changed() -> Prefs {
        Prefs {
            profile: Some("Evening".to_owned()),
            theme: "Light".to_owned(),
            motion: Motion::Reduced,
            material: Material::Mica,
            transparency: Transparency::Strong,
            left: Dock {
                shown: Shown::Closed,
                width: px(300.),
            },
            right: Dock {
                shown: Shown::Closed,
                width: px(400.),
            },
            right_tab: RightTab::Details,
            page: Spot::new(Doc::Effect(EffectKind::ColourCycle), Pick::All),
            window: Some(WindowPlace {
                bounds: Bounds::new(point(px(-1200.), px(40.)), size(px(1300.), px(800.))),
                state: WindowState::Maximised,
            }),
        }
    }

    /// Checks that preferences written and read back are the same, through a file.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn preferences_round_trip() {
        let dir = scratch("prefs-trip");
        let prefs = changed();
        files::write_atomic(&dir.join(FILE), to_toml(&prefs).unwrap().as_bytes()).unwrap();
        let (read, error) = load(&dir);
        assert!(error.is_none());
        assert_eq!(read, prefs);
        assert_eq!(
            parse(to_toml(&Prefs::default()).unwrap().as_bytes()).unwrap(),
            Prefs::default()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Checks hostile values, each left at or held to what is allowed.
    ///
    /// Widths are held to each dock's range; an unknown word, a float, and a page that is
    /// negative, past `u32`, an unknown effect or empty keep their defaults; unknown keys are
    /// passed over.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn hostile_values_are_held_or_dropped() {
        let text = format!(
            "glow = true\nmotion = \"fast\"\nnav = 7\ntheme = \"{long}\"\n\
             page = \"device:\"\n\
             [left]\nwidth = 0\nshown = \"closed\"\n[right]\nwidth = 100000\nshown = 1\n",
            long = "a".repeat(65),
        );
        let prefs = parse(text.as_bytes()).unwrap();
        let defaults = Prefs::default();
        assert_eq!(prefs.left.width, px(200.));
        assert_eq!(prefs.left.shown, Shown::Closed);
        assert_eq!(prefs.right.width, px(460.));
        assert_eq!(prefs.right.shown, Shown::Open);
        assert_eq!(prefs.motion, Motion::Full);
        assert_eq!(prefs.theme, "Dark");
        assert_eq!(prefs.page, defaults.page);
        for page in ["device:-1", "device:99999999999", "effect:glow", "device:"] {
            let read = parse(
                format!(
                    "page = \"{page}\"
"
                )
                .as_bytes(),
            )
            .unwrap();
            assert_eq!(read.page, defaults.page, "{page}");
        }
        let float = parse(b"[left]\nwidth = 250.5\n").unwrap();
        assert_eq!(float.left.width, defaults.left.width);
    }

    /// Checks a window place: one off every display, or with a part missing, is not kept; one
    /// partly on a display is; a tiny or huge size is held to the window's range.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_window_off_every_display_is_not_kept() {
        let display = Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.)));
        let place = |x: f32, y: f32| WindowPlace {
            bounds: Bounds::new(point(px(x), px(y)), size(px(1180.), px(760.))),
            state: WindowState::Windowed,
        };
        assert_eq!(
            on_screen(place(100., 100.), &[display]),
            Some(place(100., 100.))
        );
        assert_eq!(
            on_screen(place(1800., 10.), &[display]),
            Some(place(1800., 10.))
        );
        assert_eq!(on_screen(place(5000., 100.), &[display]), None);
        assert_eq!(on_screen(place(100., -500.), &[display]), None);
        assert_eq!(on_screen(place(100., 100.), &[]), None);
        let tiny = parse(b"[window]\nx = 0\ny = 0\nwidth = 1\nheight = 99999\n").unwrap();
        let bounds = tiny.window.unwrap().bounds;
        assert_eq!(
            (bounds.size.width, bounds.size.height),
            (px(1040.), px(16_384.))
        );
        assert_eq!(
            parse(b"[window]\nx = 0\ny = 0\nwidth = 900\n")
                .unwrap()
                .window,
            None
        );
    }

    /// Checks a file written before the tab bar went: its tab list, navigation entry and
    /// active tab are passed over like any unknown key, the page is the default, and the
    /// rest is still read.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_file_from_the_tab_bar_days_still_loads() {
        let old = b"theme = \"Light\"\ntabs = [\"all\", \"device:2\", \"effect:wave\"]\n\
                    active_tab = \"effect:wave\"\nnav = \"layout\"\n";
        let prefs = parse(old).unwrap();
        assert_eq!(prefs.theme, "Light");
        assert_eq!(prefs.page, Spot::new(Doc::Lights, Pick::All));
        let old_page = parse(b"theme = \"Paper\"\npage = \"settings\"\n").unwrap();
        assert_eq!(old_page.page, Spot::new(Doc::Lights, Pick::All));
        assert_eq!(old_page.theme, "Paper");
        let both = parse(b"page = \"layout\"\nactive_tab = \"effects\"\n").unwrap();
        assert_eq!(both.page.doc(), Doc::Layout);
    }

    /// Checks files that cannot be used: a missing one gives the defaults quietly; a truncated,
    /// oversized, binary or folder one gives the defaults and says why.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn unusable_files_give_the_defaults() {
        let dir = scratch("prefs-bad");
        assert!(matches!(load(&dir), (prefs, None) if prefs == Prefs::default()));
        let path = dir.join(FILE);
        let read = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            let (prefs, error) = load(&dir);
            assert_eq!(prefs, Prefs::default());
            error
        };
        let cut = read(b"theme = \"Light\"\ntabs = [\"all\", \"dev");
        assert!(matches!(cut, Some(PrefsError::Parse(_))), "{cut:?}");
        let large = read(&vec![b'#'; MAX_BYTES + 1]);
        assert!(matches!(large, Some(PrefsError::TooLarge)), "{large:?}");
        let binary = read(&[0xFF, 0xFE, 0x00]);
        assert!(matches!(binary, Some(PrefsError::NotUtf8)), "{binary:?}");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(matches!(
            load(&dir).1,
            Some(PrefsError::File(FileError::NotAFile))
        ));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Checks what the settings window is told: the file under `%APPDATA%` without the account's
    /// name, a failed write's cause until a write succeeds again, and off with no folder.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn saving_says_the_last_write_and_hides_the_account() {
        let root = std::env::temp_dir().join("alice");
        let roaming = root.join("AppData").join("Roaming");
        let env = |name: &str| (name == "APPDATA").then(|| roaming.clone().into_os_string());
        let file = roaming.join("Aurion").join(FILE);
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            shown_path(&file, env),
            format!("%APPDATA%{sep}Aurion{sep}{FILE}")
        );
        let elsewhere = std::env::temp_dir().join("shots").join(FILE);
        assert_eq!(shown_path(&elsewhere, env), elsewhere.display().to_string());
        let mut saver = Saver::new(Some(&roaming.join("Aurion")));
        assert_eq!(saver.saving(), Saving::NotWritten);
        saver.written = Some("a".to_owned());
        saver.wrote(Err(std::io::Error::other("disk full")), "a".to_owned());
        assert_eq!(saver.saving(), Saving::Failed("disk full"));
        assert_eq!(saver.unsaved.as_deref(), Some("a"));
        assert_eq!(saver.written, None);
        saver.wrote(Ok(Written::Done), "b".to_owned());
        assert_eq!(saver.saving(), Saving::Saved);
        assert_eq!(saver.unsaved, None);
        assert_eq!(Saver::new(None).saving(), Saving::Off);
    }

    /// Checks that closing writes what the app shows now, though no render queued it, and
    /// that the save state says not written while a change waits, never saved.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn closing_writes_what_no_render_queued() {
        let dir = scratch("prefs-close");
        let mut saver = Saver::new(Some(&dir));
        saver.wrote(Ok(Written::Done), "older".to_owned());
        assert_eq!(saver.saving(), Saving::Saved);
        assert!(saver.queue(changed()).is_some());
        assert_eq!(saver.saving(), Saving::NotWritten);
        assert!(saver.queue(changed()).is_none());
        saver.flush();
        assert_eq!(saver.saving(), Saving::Saved);
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(text.contains("theme = \"Light\""), "{text}");
        assert!(text.contains("motion = \"reduced\""), "{text}");
        assert!(Saver::new(None).queue(changed()).is_none());
    }

    /// Checks that a failed write's text is written again on close, though nothing changed.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_failed_write_is_retried_on_close() {
        let dir = scratch("prefs-retry");
        let mut saver = Saver::new(Some(&dir));
        saver.wrote(
            Err(std::io::Error::other("disk full")),
            "theme = \"Paper\"\n".to_owned(),
        );
        assert_eq!(saver.saving(), Saving::Failed("disk full"));
        saver.flush();
        assert_eq!(saver.saving(), Saving::Saved);
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE)).unwrap(),
            "theme = \"Paper\"\n"
        );
    }

    /// Checks the window look in the file: each word read back, the see-through default when
    /// the keys are missing, and hostile values (a number, an unknown word, a table, a long
    /// string) left at the default.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_window_look_is_kept_and_checked() {
        let read = |text: &str| parse(text.as_bytes()).unwrap();
        let kept = read("material = \"opaque\"\ntransparency = \"subtle\"\n");
        assert_eq!(
            (kept.material, kept.transparency),
            (Material::Opaque, Transparency::Subtle)
        );
        let missing = read("theme = \"Dark\"\n");
        assert_eq!(
            (missing.material, missing.transparency),
            (Material::Blurred, Transparency::Default)
        );
        let long = "m".repeat(5000);
        for hostile in [
            "material = 3\ntransparency = true\n".to_owned(),
            "material = \"glass\"\ntransparency = \"Strong\"\n".to_owned(),
            "[material]\nkind = \"mica\"\n".to_owned(),
            format!("material = \"{long}\"\n"),
        ] {
            let prefs = read(&hostile);
            assert_eq!(
                (prefs.material, prefs.transparency),
                (Material::Blurred, Transparency::Default),
                "{hostile}"
            );
        }
        let text = to_toml(&changed()).unwrap();
        assert!(text.contains("material = \"mica\""), "{text}");
        assert!(text.contains("transparency = \"strong\""), "{text}");
    }

    /// Checks the folders a shown path will not name: an empty, a relative and a root
    /// `APPDATA` each leave the path as it is, which they would otherwise all prefix.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn empty_relative_and_root_folders_name_nothing() {
        let file = std::env::temp_dir().join("alice").join(FILE);
        let as_is = file.display().to_string();
        let with =
            |value: OsString| shown_path(&file, |name| (name == "APPDATA").then(|| value.clone()));
        assert_eq!(with(OsString::new()), as_is);
        assert_eq!(with(OsString::from("Roaming")), as_is);
        let root = file
            .ancestors()
            .last()
            .unwrap_or(&file)
            .as_os_str()
            .to_owned();
        assert_eq!(with(root), as_is);
    }

    /// Checks the config folder: `APPDATA` first, then `XDG_CONFIG_HOME`, then `HOME`, a
    /// relative value passed over, and none without any.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_config_folder_follows_the_environment() {
        let root = std::env::temp_dir();
        let given = |pairs: Vec<(&'static str, PathBuf)>| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.clone().into_os_string())
            }
        };
        let all = given(vec![
            ("APPDATA", root.join("roaming")),
            ("HOME", root.join("home")),
        ]);
        assert_eq!(config_dir(all), Some(root.join("roaming").join("Aurion")));
        let linux = given(vec![
            ("APPDATA", PathBuf::from("relative")),
            ("HOME", root.join("home")),
        ]);
        assert_eq!(
            config_dir(linux),
            Some(root.join("home").join(".config").join("aurion"))
        );
        assert_eq!(config_dir(given(Vec::new())), None);
    }

    /// Checks page words: each page back from its word, and words that name no page refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn pages_have_words() {
        let at = Spot::new;
        for spot in [
            at(Doc::Lights, Pick::All),
            at(Doc::Lights, Pick::Device(DeviceId::new(2))),
            at(Doc::Effect(EffectKind::ColourCycle), Pick::All),
            at(Doc::Layout, Pick::All),
            at(Doc::Effects, Pick::All),
        ] {
            assert_eq!(doc_of(&doc_word(spot)), Some(spot));
        }
        for word in [
            "",
            "device:",
            "device:+3",
            "effect:",
            "effect:Solid",
            "effect:glow",
            "device:-1",
            "device:99999999999",
            "device:4294967296",
            "nav:1",
            "All",
            "settings",
        ] {
            assert_eq!(doc_of(word), None, "{word}");
        }
    }
}
