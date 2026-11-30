//! The UI preferences kept between runs: the theme, the docks, LED animation, the open tabs and
//! page, and where the window was.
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
use crate::fade::{End, Fade};
use crate::files::{self, FileError, from_word, word};
use crate::model::Pick;
use crate::names;
use crate::nav::Nav;
use crate::pages::layout::units;
use crate::palette::SYSTEM;
use crate::theme;
use crate::workspace::{Doc, Row, Tabs};

/// The preference file's name in the config folder.
pub(crate) const FILE: &str = "preferences.toml";
/// The most bytes the preference file may have.
const MAX_BYTES: usize = 64 * 1024;
/// The most tabs reopened; the rest of a longer list is dropped.
const MAX_TABS: usize = 32;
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
    /// The left dock.
    pub(crate) left: Dock,
    /// The right dock.
    pub(crate) right: Dock,
    /// The right dock's tab.
    pub(crate) right_tab: RightTab,
    /// The left dock's navigation tab.
    pub(crate) nav: Nav,
    /// The open tabs, left to right; checked against the devices when applied.
    pub(crate) tabs: Vec<Doc>,
    /// The active tab.
    pub(crate) active: Doc,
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
            left: open_dock(theme::LEFT_DOCK),
            right: open_dock(theme::RIGHT_DOCK),
            right_tab: RightTab::Lighting,
            nav: Nav::Devices,
            tabs: vec![Doc::Lights(Pick::All)],
            active: Doc::Lights(Pick::All),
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
    let tabs: Vec<Doc> = table
        .get("tabs")
        .and_then(Value::as_array)
        .map(|tabs| {
            tabs.iter()
                .take(MAX_TABS)
                .filter_map(|tab| tab.as_str().and_then(doc_of))
                .collect()
        })
        .unwrap_or(defaults.tabs);
    Ok(Prefs {
        theme: text_of(&table, "theme")
            .filter(|name| name.chars().count() <= MAX_THEME_CHARS)
            .map_or(defaults.theme, str::to_owned),
        motion: word_of(&table, "motion").unwrap_or(defaults.motion),
        left: dock(table.get("left"), theme::LEFT_DOCK, defaults.left),
        right: dock(table.get("right"), theme::RIGHT_DOCK, defaults.right),
        right_tab: word_of(&table, "right_tab").unwrap_or(defaults.right_tab),
        nav: word_of(&table, "nav").unwrap_or(defaults.nav),
        tabs,
        active: text_of(&table, "active_tab")
            .and_then(doc_of)
            .unwrap_or(defaults.active),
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

/// Returns the word the file writes for tab `doc`.
fn doc_word(doc: Doc) -> String {
    match doc {
        Doc::Lights(Pick::All) => "all".to_owned(),
        Doc::Lights(Pick::Device(id)) => format!("device:{}", id.get()),
        Doc::Effects => "effects".to_owned(),
        Doc::Effect(effect) => format!("effect:{}", word(effect)),
        Doc::Layout => "layout".to_owned(),
        Doc::Settings => "settings".to_owned(),
    }
}

/// Returns the tab the file's word `text` names, or `None` when it names none.
fn doc_of(text: &str) -> Option<Doc> {
    match text.split_once(':') {
        Some(("device", id)) if id.bytes().all(|byte| byte.is_ascii_digit()) => id
            .parse::<u32>()
            .ok()
            .map(|id| Doc::Lights(Pick::Device(DeviceId::new(id)))),
        Some(("effect", effect)) => from_word::<EffectKind>(effect).map(Doc::Effect),
        Some(_) => None,
        None => [
            Doc::Lights(Pick::All),
            Doc::Effects,
            Doc::Layout,
            Doc::Settings,
        ]
        .into_iter()
        .find(|doc| doc_word(*doc) == text),
    }
}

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
    table.insert("nav".to_owned(), word(prefs.nav).into());
    table.insert("right_tab".to_owned(), word(prefs.right_tab).into());
    let tabs = prefs.tabs.iter().map(|doc| doc_word(*doc).into()).collect();
    table.insert("tabs".to_owned(), Value::Array(tabs));
    table.insert("active_tab".to_owned(), doc_word(prefs.active).into());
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
    /// The text due to be written and the timer that writes it.
    pending: Option<(String, Task<()>)>,
    /// Whether a write has failed, so the failure is reported once.
    failed: bool,
}

impl Saver {
    /// Returns a saver writing the preference file of the config folder `dir`, or nothing
    /// without one.
    pub(crate) fn new(dir: Option<&Path>) -> Self {
        Self {
            path: dir.map(|dir| dir.join(FILE)),
            ..Self::default()
        }
    }

    /// Returns the file the preferences are written to, or `None` when nothing is kept.
    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

impl Lights {
    /// Returns the preferences the app shows now in `window`.
    pub(crate) fn prefs(&self, window: &Window) -> Prefs {
        let theme = match self.choice {
            Choice::System => SYSTEM.to_owned(),
            Choice::Theme(id) => self
                .themes
                .get(id)
                .map_or_else(|| Prefs::default().theme, |theme| theme.name.to_string()),
        };
        let (bounds, state) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, WindowState::Windowed),
            WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => {
                (bounds, WindowState::Maximised)
            }
        };
        Prefs {
            theme,
            motion: self.motion,
            left: self.left,
            right: self.right,
            right_tab: self.right_tab,
            nav: self.nav,
            tabs: self.tabs.docs().to_vec(),
            active: self.tabs.active(),
            window: Some(WindowPlace { bounds, state }),
            profile: self
                .shelf
                .active
                .and_then(|id| self.shelf.get(id))
                .map(|profile| profile.name.clone()),
        }
    }

    /// Shows what `prefs` keep: the theme, the docks, LED animation and the tabs; a tab whose
    /// device is gone is dropped, and a theme no longer on offer is reported and left at the
    /// default.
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
        self.left = prefs.left;
        self.right = prefs.right;
        let settled = |dock: Dock| {
            Fade::settled(match dock.shown {
                Shown::Open => End::High,
                Shown::Closed => End::Low,
            })
        };
        self.left_fade = settled(self.left);
        self.right_fade = settled(self.right);
        self.right_tab = prefs.right_tab;
        self.nav = prefs.nav;
        let list = self.model.read(cx);
        let here = |doc: &Doc| match doc {
            Doc::Lights(Pick::Device(id)) => list.get(*id).is_some(),
            Doc::Lights(Pick::All)
            | Doc::Effects
            | Doc::Effect(_)
            | Doc::Layout
            | Doc::Settings => true,
        };
        let tabs = prefs.tabs.iter().copied().filter(here);
        self.tabs = Tabs::restored(tabs, prefs.active);
        if let Some(id) = prefs
            .profile
            .as_deref()
            .and_then(|name| self.shelf.named(name))
        {
            self.pick_profile(id, window, cx);
        }
        match self.tabs.active() {
            Doc::Lights(Pick::Device(id)) => self.select(Row::Device(id), window, cx),
            Doc::Lights(Pick::All)
            | Doc::Effects
            | Doc::Effect(_)
            | Doc::Layout
            | Doc::Settings => {
                self.row = Row::All;
                self.sync_controls(window, cx);
            }
        }
    }

    /// Schedules the preferences to be written [`WRITE_DELAY`] from now when they differ from
    /// what was last written; a later change before then takes the earlier one's place.
    pub(crate) fn keep_prefs(&mut self, window: &Window, cx: &Context<'_, Self>) {
        let Some(path) = self.saver.path.clone() else {
            return;
        };
        let Ok(text) = to_toml(&self.prefs(window)) else {
            return;
        };
        if self.saver.written.as_ref() == Some(&text) {
            return;
        }
        self.saver.written = Some(text.clone());
        let due = text.clone();
        let task = cx.spawn(async move |this, app| {
            app.background_executor().timer(WRITE_DELAY).await;
            let written = app
                .background_executor()
                .spawn(async move { files::write_atomic(&path, due.as_bytes()) })
                .await;
            this.update(app, |this, _| {
                this.saver.pending = None;
                this.saver.wrote(&written);
            })
            .unwrap_or_default();
        });
        self.saver.pending = Some((text, task));
    }

    /// Writes the preferences due to be written at once, as the window closes.
    pub(crate) fn flush_prefs(&mut self) {
        let (Some(path), Some((text, _))) = (self.saver.path.clone(), self.saver.pending.take())
        else {
            return;
        };
        let written = files::write_atomic(&path, text.as_bytes());
        self.saver.wrote(&written);
    }
}

impl Saver {
    /// Reports the first write that failed, once.
    fn wrote(&mut self, written: &std::io::Result<()>) {
        if let (Err(error), false) = (written, self.failed) {
            self.failed = true;
            crate::report(&format!("preferences could not be saved: {error}"));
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
            left: Dock {
                shown: Shown::Closed,
                width: px(300.),
            },
            right: Dock {
                shown: Shown::Closed,
                width: px(400.),
            },
            right_tab: RightTab::Details,
            nav: Nav::Layout,
            tabs: vec![
                Doc::Lights(Pick::All),
                Doc::Lights(Pick::Device(DeviceId::new(2))),
                Doc::Effect(EffectKind::ColourCycle),
                Doc::Layout,
            ],
            active: Doc::Effect(EffectKind::ColourCycle),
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

    /// Checks hostile values: widths held to each dock's range, an unknown word, a float, a
    /// negative or huge tab and too many tabs left at or cut to what is allowed, and unknown
    /// keys passed over.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn hostile_values_are_held_or_dropped() {
        let text = format!(
            "glow = true\nmotion = \"fast\"\nnav = 7\ntheme = \"{long}\"\n\
             tabs = [\"device:-1\", \"device:99999999999\", \"effect:glow\", \"layout\", {many}]\n\
             active_tab = \"device:\"\n\
             [left]\nwidth = 0\nshown = \"closed\"\n[right]\nwidth = 100000\nshown = 1\n",
            long = "a".repeat(65),
            many = vec!["\"settings\""; 40].join(", "),
        );
        let prefs = parse(text.as_bytes()).unwrap();
        let defaults = Prefs::default();
        assert_eq!(prefs.left.width, px(200.));
        assert_eq!(prefs.left.shown, Shown::Closed);
        assert_eq!(prefs.right.width, px(460.));
        assert_eq!(prefs.right.shown, Shown::Open);
        assert_eq!((prefs.motion, prefs.nav), (Motion::Full, Nav::Devices));
        assert_eq!(prefs.theme, "Dark");
        assert_eq!(prefs.active, defaults.active);
        assert_eq!(prefs.tabs.first(), Some(&Doc::Layout));
        assert_eq!(prefs.tabs.len(), MAX_TABS - 3);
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

    /// Checks tab words: each tab back from its word, and words that name no tab refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn tabs_have_words() {
        for doc in changed()
            .tabs
            .into_iter()
            .chain([Doc::Effects, Doc::Settings])
        {
            assert_eq!(doc_of(&doc_word(doc)), Some(doc));
        }
        for word in [
            "",
            "device:",
            "device:+3",
            "effect:",
            "effect:Solid",
            "nav:1",
            "All",
        ] {
            assert_eq!(doc_of(word), None, "{word}");
        }
    }
}
