//! Aurion's desktop app: a GPUI view over the lighting service's device model.
//!
//! It shows the service's devices and sends every change to it as a command, starting the
//! service from beside itself when none runs ([`service`]); it never touches a device. It
//! animates its previews through [`aurion_engine::render`]. Started with `--samples`, it shows
//! the sample devices in [`sample`] with no service; with `--no-devices`, the empty state.

mod about;
mod actions;
mod app;
mod art;
mod centre;
mod chooser;
mod colour;
mod fade;
mod files;
mod finder;
mod hardware;
mod icons;
mod kit;
mod leds;
mod left;
mod lighting;
mod link;
mod lists;
mod live;
mod material;
mod model;
mod names;
mod nav;
mod pace;
mod pages;
mod palette;
mod panel;
mod params;
mod prefs;
mod profiles;
mod right;
mod rings;
mod sample;
mod selection;
mod service;
mod settings;
mod setup;
mod theme;
mod titlebar;
mod workspace;

use std::ffi::OsString;
use std::path::PathBuf;

use gpui_kit::component::TitleBar;
use gpui_kit::{App, Bounds, WindowBounds, WindowOptions, px, size};

use crate::app::{Boot, Fps, Page, Start};
use crate::prefs::Prefs;

/// The argument that starts the app with no devices.
const NO_DEVICES: &str = "--no-devices";
/// The argument that starts the app on the sample devices, with no service.
const SAMPLES: &str = "--samples";
/// The argument that starts the app on the component kit's review page.
const KIT: &str = "--kit";
/// The argument that shows the frame rate in the page header.
const FPS: &str = "--fps";
/// The argument whose next argument is the config folder, used in place of the user's own.
const CONFIG_DIR: &str = "--config-dir";

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Args {
    /// What the app starts with.
    start: Start,
    /// The config folder given with [`CONFIG_DIR`].
    config: Option<PathBuf>,
    /// Whether [`FPS`] was given.
    fps: Fps,
}

/// Why the command line was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
enum ArgError {
    /// An argument that takes a value came last.
    #[error("{0} needs a folder after it")]
    MissingValue(&'static str),
}

/// Returns what `args`, without the program's name, ask for; arguments it does not know are
/// passed over.
///
/// # Errors
///
/// [`ArgError::MissingValue`] when [`CONFIG_DIR`] has nothing after it.
fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Args, ArgError> {
    let mut parsed = Args {
        start: Start::Service,
        config: None,
        fps: Fps::Hidden,
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some(NO_DEVICES) => parsed.start = Start::Empty,
            Some(SAMPLES) => parsed.start = Start::Samples,
            Some(KIT) => parsed.start = Start::Kit,
            Some(FPS) => parsed.fps = Fps::Shown,
            Some(CONFIG_DIR) => {
                let dir = args.next().ok_or(ArgError::MissingValue(CONFIG_DIR))?;
                parsed.config = Some(PathBuf::from(dir));
            }
            Some(_) | None => {}
        }
    }
    Ok(parsed)
}

/// Returns the preferences in `config`, reporting a file that could not be used.
fn read_prefs(config: Option<&std::path::Path>) -> Prefs {
    let Some(dir) = config else {
        return Prefs::default();
    };
    let (prefs, error) = prefs::load(dir);
    if let Some(error) = error {
        let shown = dir.join(prefs::FILE).display().to_string();
        report(&format!(
            "preferences {}: {error}; using the defaults",
            shown.escape_debug()
        ));
    }
    prefs
}

/// Returns the bounds the window opens with: where it was when that is still on a display,
/// else centred at its opening size.
fn opening_bounds(prefs: &Prefs, cx: &App) -> WindowBounds {
    let displays: Vec<_> = cx
        .displays()
        .iter()
        .map(|display| display.bounds())
        .collect();
    prefs
        .window
        .and_then(|place| prefs::on_screen(place, &displays))
        .map_or_else(
            || {
                let (width, height) = theme::WINDOW_OPEN;
                WindowBounds::Windowed(Bounds::centered(None, size(px(width), px(height)), cx))
            },
            prefs::WindowPlace::window_bounds,
        )
}

/// Opens the main window and runs the app until it closes.
fn main() {
    let args = match parse_args(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            report(&error);
            return;
        }
    };
    let devices = match app::devices(args.start) {
        Ok(devices) => devices,
        Err(error) => {
            report(&error);
            return;
        }
    };
    let (mut found, refused) = palette::load_user_themes(&themes_dir());
    for (path, error) in refused {
        let shown = path.display().to_string();
        report(&format!("theme {}: {error}", shown.escape_debug()));
    }
    let mut themes = palette::built_in();
    themes.append(&mut found);
    let config = args
        .config
        .or_else(|| prefs::config_dir(|name| std::env::var_os(name)));
    let prefs = read_prefs(config.as_deref());
    let (shelf, skipped) = profiles::Shelf::load(config.as_deref());
    for (path, error) in skipped {
        let shown = path.display().to_string();
        report(&format!("profile {}: {error}", shown.escape_debug()));
    }
    gpui_kit::application()
        .with_assets(icons::Icons)
        .run(move |cx| {
            gpui_kit::init(cx);
            let (transitions, fonts) = theme::install(&palette::DARK, cx);
            if let Err(error) = fonts {
                report(&error);
            }
            let (min_width, min_height) = theme::WINDOW_MIN;
            let options = WindowOptions {
                window_bounds: Some(opening_bounds(&prefs, cx)),
                window_min_size: Some(size(px(min_width), px(min_height))),
                window_background: prefs.material.appearance(),
                app_id: Some("aurion".to_owned()),
                ..TitleBar::window_options()
            };
            let boot = Boot {
                themes: palette::Themes::new(themes),
                start: args.start,
                page: match args.start {
                    Start::Kit => Page::Kit,
                    Start::Service | Start::Samples | Start::Empty => Page::Workspace,
                },
                prefs,
                config,
                shelf,
                fps: args.fps,
                transitions,
            };
            if let Err(error) = gpui_kit::open_window(options, cx, |window, cx| {
                live::root(devices, boot, window, cx)
            }) {
                report(&error);
                cx.quit();
            }
        });
}

/// Returns the folder user themes are read from: `themes` next to the executable.
fn themes_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("themes")))
        .unwrap_or_else(|| PathBuf::from("themes"))
}

/// Tells the user on stderr what went wrong, once per cause and never per frame.
///
/// The window could not open, the bundled fonts did not load and the fallback fonts are in
/// use, or a theme, preference or profile file was skipped or could not be saved.
#[expect(
    clippy::print_stderr,
    reason = "the app has no log yet, and stderr is the one place that says why"
)]
pub(crate) fn report(error: &dyn std::fmt::Display) {
    eprintln!("aurion: {error}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns `args` as the command line's arguments.
    fn line(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    /// Checks the command line: the start, the frame rate and the config folder in any order, unknown
    /// arguments passed over, and a config folder flag with nothing after it refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn arguments_choose_the_start_and_folder() {
        let both = parse_args(line(&["--config-dir", "shots", "--x", "--no-devices"])).unwrap();
        assert_eq!(both.start, Start::Empty);
        assert_eq!(both.config, Some(PathBuf::from("shots")));
        assert_eq!(both.fps, Fps::Hidden);
        assert_eq!(parse_args(line(&["--fps"])).unwrap().fps, Fps::Shown);
        assert_eq!(parse_args(line(&[])).unwrap().start, Start::Service);
        assert_eq!(
            parse_args(line(&["--samples"])).unwrap().start,
            Start::Samples
        );
        assert_eq!(parse_args(line(&["--kit"])).unwrap().config, None);
        assert_eq!(
            parse_args(line(&["--kit", "--config-dir"])),
            Err(ArgError::MissingValue("--config-dir"))
        );
    }
}
