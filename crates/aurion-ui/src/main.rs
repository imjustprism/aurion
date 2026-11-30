//! Aurion's desktop app: a GPUI view over the lighting service's device model.
//!
//! The service does not exist yet, so the app shows the sample devices in [`sample`] and
//! animates them through `aurion-engine` in [`render`]. It never touches a device. Started with
//! `--no-devices`, it shows the empty state until the user looks again.

mod app;
mod centre;
mod colour;
mod fade;
mod icons;
mod kit;
mod leds;
mod left;
mod lighting;
mod lists;
mod live;
mod model;
mod nav;
mod pages;
mod palette;
mod params;
mod render;
mod right;
mod sample;
mod selection;
mod setup;
mod status;
mod theme;
mod titlebar;
mod workspace;

use gpui_kit::component::TitleBar;
use gpui_kit::{Bounds, WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size};

use crate::app::{Page, Start};

/// The argument that starts the app with no devices.
const NO_DEVICES: &str = "--no-devices";
/// The argument that starts the app on the component kit's review page.
const KIT: &str = "--kit";

/// Opens the main window and runs the app until it closes.
fn main() {
    let start = std::env::args_os()
        .skip(1)
        .find_map(|arg| match arg.to_str() {
            Some(NO_DEVICES) => Some(Start::Empty),
            Some(KIT) => Some(Start::Kit),
            Some(_) | None => None,
        })
        .unwrap_or(Start::Samples);
    let devices = match app::devices(start) {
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
    gpui_kit::application()
        .with_assets(icons::Icons)
        .run(move |cx| {
            gpui_kit::init(cx);
            if let Err(error) = theme::install(&palette::DARK, cx) {
                report(&error);
            }
            let (width, height) = theme::WINDOW_OPEN;
            let (min_width, min_height) = theme::WINDOW_MIN;
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(width), px(height)),
                    cx,
                ))),
                window_min_size: Some(size(px(min_width), px(min_height))),
                window_background: WindowBackgroundAppearance::Opaque,
                app_id: Some("aurion".to_owned()),
                ..TitleBar::window_options()
            };
            if let Err(error) = gpui_kit::open_window(options, cx, |window, cx| {
                let page = match start {
                    Start::Kit => Page::Kit,
                    Start::Samples | Start::Empty => Page::Workspace,
                };
                live::root(devices, (palette::Themes::new(themes), page), window, cx)
            }) {
                report(&error);
                cx.quit();
            }
        });
}

/// Returns the folder user themes are read from: `themes` next to the executable.
fn themes_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("themes")))
        .unwrap_or_else(|| std::path::PathBuf::from("themes"))
}

/// Tells the user on stderr what went wrong: the window could not open, the bundled fonts
/// did not load and the fallback fonts are in use, or a theme file was skipped.
#[expect(
    clippy::print_stderr,
    reason = "before the window opens, stderr is the only place left to say why"
)]
fn report(error: &dyn std::fmt::Display) {
    eprintln!("aurion: {error}");
}
