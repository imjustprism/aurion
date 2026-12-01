//! The popover frame menus and selects open in.

use aurion_proto::DeviceId;
use gpui_kit::{App, Div, ElementId, InteractiveElement as _, Styled as _, div, px};

use crate::app::Lights;
use crate::palette::pal;
use crate::theme;

/// The least width of a popover.
const MIN_WIDTH: f32 = 168.;
/// The app menu's width, as the design draws it.
const APP_MENU_WIDTH: f32 = 264.;

/// Which popover is open, keying its fade in: each kind its own key, and each device's menu
/// its own, so opening one where another was fades it in afresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Popover {
    /// The menu of the select with this id.
    Select(&'static str),
    /// The context menu of this device.
    DeviceMenu(DeviceId),
    /// The profile chooser's menu of actions.
    ProfileMenu,
    /// The profile chooser's naming or delete popover.
    ProfileForm,
    /// The command palette.
    Finder,
    /// The app menu in the titlebar.
    AppMenu,
    /// The kit page's sample popover.
    Kit,
}

impl Popover {
    /// Returns the key its fade is kept by.
    fn key(self) -> ElementId {
        match self {
            Self::Select(id) => ElementId::NamedInteger(format!("popover-select-{id}").into(), 0),
            Self::DeviceMenu(id) => {
                ElementId::NamedInteger("popover-device-menu".into(), u64::from(id.get()))
            }
            Self::ProfileMenu => ElementId::Name("popover-profile-menu".into()),
            Self::ProfileForm => ElementId::Name("popover-profile-form".into()),
            Self::Finder => ElementId::Name("popover-finder".into()),
            Self::AppMenu => ElementId::Name("popover-app-menu".into()),
            Self::Kit => ElementId::Name("popover-kit".into()),
        }
    }
}

/// Returns the least width of popover `key`: the app menu's own, else the shared least.
const fn least_width(key: Popover) -> f32 {
    match key {
        Popover::AppMenu => APP_MENU_WIDTH,
        Popover::Select(_)
        | Popover::DeviceMenu(_)
        | Popover::ProfileMenu
        | Popover::ProfileForm
        | Popover::Finder
        | Popover::Kit => MIN_WIDTH,
    }
}

/// Returns an empty popover keyed `key`: the raised centre fill inside a hairline, flat.
///
/// It fades in over the colour fade each time it opens and never slides. It occludes the
/// pointer, so a press on it never reaches a control drawn under it.
pub(crate) fn popover(key: Popover, screen: &Lights, cx: &App) -> Div {
    div()
        .opacity(screen.fades.opening(&key.key(), screen.clock))
        .occlude()
        .flex()
        .flex_col()
        .min_w(px(least_width(key)))
        .p(theme::SPACE_4)
        .rounded(theme::RADIUS_CARD)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .bg(pal(cx).panel)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the least widths: the app menu 264 px as the board draws it, the rest 168.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_app_menu_is_the_boards_width() {
        assert!((least_width(Popover::AppMenu) - 264.).abs() < f32::EPSILON);
        assert!((least_width(Popover::Finder) - 168.).abs() < f32::EPSILON);
    }

    /// Checks that popovers are keyed apart: two devices' menus, the profile menu and form,
    /// and a select whose id names another kind.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_popover_has_its_own_key() {
        let keys = [
            Popover::DeviceMenu(DeviceId::new(1)),
            Popover::DeviceMenu(DeviceId::new(2)),
            Popover::ProfileMenu,
            Popover::ProfileForm,
            Popover::Finder,
            Popover::Kit,
            Popover::Select("finder"),
            Popover::Select("effect"),
        ]
        .map(Popover::key);
        for (index, key) in keys.iter().enumerate() {
            assert!(
                keys.iter().skip(index + 1).all(|other| other != key),
                "{key:?}"
            );
        }
    }
}
