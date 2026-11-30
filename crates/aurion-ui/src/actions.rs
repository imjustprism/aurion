//! Every action the app offers, as one table: what it says, its icon, its shortcut and what it
//! does.
//!
//! The command palette lists it, the shortcuts are matched against it, the device menu shows a
//! device's own actions from it, and the titlebar's page and panel buttons, the app menu and
//! their tooltips read their words and key caps from it.
//!
//! The page and panel actions are built from the navigation entries and the panel sides, and
//! the rest from the devices, effects, themes and profiles on offer, so adding one of those
//! adds its action with no list to keep. The app's own commands, the variants with no value,
//! are listed once, in [`Action::plain`]; a test matches every variant, so a new one cannot
//! be left out of it unseen.

use aurion_core::{EffectKind, VariantArray as _};
use aurion_proto::{Device, DeviceId};
use gpui_kit::assets::IconName;
use gpui_kit::{App, ClipboardItem, Context, Keystroke, SharedString, Window};

use crate::app::{Choice, Lights, Motion, Shown, Side};
use crate::kit::menu::Anchor;
use crate::model::{self, kind_icon};
use crate::nav::Nav;
use crate::palette::{Base, SYSTEM, ThemeId};
use crate::profiles::ProfileId;
use crate::selection::Selection;
use crate::settings::Category;
use crate::workspace::Row;

/// One thing the user can ask the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// Shows a navigation entry's page.
    Go(Nav),
    /// Opens or closes the dock on a side.
    Toggle(Side),
    /// Opens the command palette.
    Palette,
    /// Opens the settings window, or brings it to the front.
    Settings,
    /// Opens the settings window on About.
    About,
    /// Turns reduced LED animation on or off.
    Motion,
    /// Opens the profile chooser's menu of actions.
    ProfileMenu,
    /// Selects a row of the devices tree: All lights or a device.
    Select(Row),
    /// Opens a device's LED count form.
    Counts(DeviceId),
    /// Copies a device's USB id to the clipboard.
    CopyUsb(DeviceId),
    /// Gives the selected lights an effect.
    Effect(EffectKind),
    /// Chooses a theme.
    Theme(Choice),
    /// Shows a profile.
    Profile(ProfileId),
    /// Writes what is due and quits the app.
    Quit,
}

impl Action {
    /// Returns the shortcuts that run the action, as key caps write them; the first is the one
    /// shown.
    pub(crate) const fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Go(Nav::Devices) => &["Ctrl+1"],
            Self::Go(Nav::Effects) => &["Ctrl+2"],
            Self::Go(Nav::Layout) => &["Ctrl+3"],
            Self::Settings => &["Ctrl+,"],
            Self::Toggle(Side::Left) => &["Ctrl+B"],
            Self::Toggle(Side::Right) => &["Ctrl+Alt+B"],
            Self::Palette => &["Ctrl+Shift+P", "Ctrl+K"],
            Self::Select(_)
            | Self::Counts(_)
            | Self::CopyUsb(_)
            | Self::Effect(_)
            | Self::Theme(_)
            | Self::Profile(_)
            | Self::Quit
            | Self::About
            | Self::Motion
            | Self::ProfileMenu => &[],
        }
    }

    /// Returns whether the action's button shows in the selected tone while `lit` holds: a
    /// page while it is shown, a panel, popover or window while it is open, reduced
    /// animation while it is on; the rest never.
    pub(crate) fn state(self, lit: Lit) -> Selection {
        let open = |shown: Shown| Selection::of(&shown, &Shown::Open);
        match self {
            Self::Go(nav) => Selection::of(&nav, &lit.nav),
            Self::Toggle(Side::Left) => open(lit.left),
            Self::Toggle(Side::Right) => open(lit.right),
            Self::Palette => open(lit.finder),
            Self::ProfileMenu => open(lit.profile_menu),
            Self::Settings => match lit.settings {
                Some(Category::Appearance | Category::General) => Selection::Selected,
                Some(Category::About) | None => Selection::Unselected,
            },
            Self::About => Selection::of(&lit.settings, &Some(Category::About)),
            Self::Motion => Selection::of(&lit.motion, &Motion::Reduced),
            Self::Quit
            | Self::Theme(_)
            | Self::Profile(_)
            | Self::Effect(_)
            | Self::Select(_)
            | Self::CopyUsb(_)
            | Self::Counts(_) => Selection::Unselected,
        }
    }

    /// Returns the theme switch for a theme of `base`: the built-in Light from a dark theme,
    /// Dark from a light one.
    pub(crate) const fn theme_switch(base: Base) -> Self {
        Self::Theme(Choice::Theme(match base {
            Base::Dark => ThemeId::LIGHT,
            Base::Light => ThemeId::DEFAULT,
        }))
    }

    /// Returns the shortcut a key cap shows for the action, if it has one.
    pub(crate) fn shortcut(self) -> Option<&'static str> {
        self.keys().first().copied()
    }

    /// Returns every action that acts on no one device, effect, theme or profile: each page,
    /// each panel and the app's own commands, quitting last.
    fn plain() -> impl Iterator<Item = Self> {
        Nav::VARIANTS
            .iter()
            .map(|nav| Self::Go(*nav))
            .chain(Side::VARIANTS.iter().map(|side| Self::Toggle(*side)))
            .chain([
                Self::Palette,
                Self::Settings,
                Self::About,
                Self::Motion,
                Self::ProfileMenu,
                Self::Quit,
            ])
    }

    /// Returns the actions that have shortcuts: those of [`Action::plain`] whose
    /// [`Action::keys`] name any.
    fn bound() -> impl Iterator<Item = Self> {
        Self::plain().filter(|action| !action.keys().is_empty())
    }

    /// Returns the action whose shortcut `keystroke` presses.
    pub(crate) fn of_keystroke(keystroke: &Keystroke) -> Option<Self> {
        Self::bound().find(|action| action.keys().iter().any(|keys| pressed(keys, keystroke)))
    }

    /// Returns the action's icon.
    pub(crate) fn icon(self) -> IconName {
        match self {
            Self::Go(nav) => nav.icon(),
            Self::Toggle(Side::Left) => IconName::PanelLeft,
            Self::Toggle(Side::Right) => IconName::PanelRight,
            Self::Palette => IconName::Search,
            Self::Settings => IconName::Settings,
            Self::About => IconName::Info,
            Self::Motion => IconName::Pause,
            Self::Select(_) => Nav::Devices.icon(),
            Self::Counts(_) => IconName::Settings2,
            Self::CopyUsb(_) => IconName::Copy,
            Self::Effect(_) => Nav::Effects.icon(),
            Self::Theme(_) => IconName::Contrast,
            Self::Profile(_) | Self::ProfileMenu => IconName::Layers,
            Self::Quit => IconName::Close,
        }
    }

    /// Returns what the action says in the palette, or `None` when what it acts on is gone.
    pub(crate) fn label(self, screen: &Lights, cx: &App) -> Option<String> {
        Some(match self {
            Self::Go(nav) => format!("Go to {}", nav.name()),
            Self::Toggle(Side::Left) => "Toggle sidebar".to_owned(),
            Self::Toggle(Side::Right) => "Toggle lighting dock".to_owned(),
            Self::Palette => "Open the command palette".to_owned(),
            Self::Settings => "Open settings".to_owned(),
            Self::About => "About Aurion".to_owned(),
            Self::Motion => motion_label(screen.motion).to_owned(),
            Self::ProfileMenu => "Profile actions".to_owned(),
            Self::Select(Row::All) => "Select All lights".to_owned(),
            Self::Select(Row::Device(id) | Row::Zone(id, _)) => {
                format!("Select {}", named(screen, id, cx)?)
            }
            Self::Counts(id) => format!("Set LED counts: {}", named(screen, id, cx)?),
            Self::CopyUsb(id) => format!("Copy USB id: {}", named(screen, id, cx)?),
            Self::Effect(effect) => format!("Set effect: {}", effect.name()),
            Self::Theme(Choice::System) => format!("Theme: {SYSTEM}"),
            Self::Theme(Choice::Theme(id)) => format!("Theme: {}", screen.themes.get(id)?.name),
            Self::Profile(id) => format!("Profile: {}", screen.shelf.get(id)?.name),
            Self::Quit => "Quit Aurion".to_owned(),
        })
    }

    /// Returns the icon to show for a device row's action, its kind's, else the action's.
    pub(crate) fn glyph(self, screen: &Lights, cx: &App) -> IconName {
        match self {
            Self::Select(Row::Device(id) | Row::Zone(id, _)) => screen
                .model
                .read(cx)
                .get(id)
                .map_or_else(|| self.icon(), |device| kind_icon(device.kind)),
            Self::Go(_)
            | Self::Toggle(_)
            | Self::Palette
            | Self::Settings
            | Self::About
            | Self::Motion
            | Self::ProfileMenu
            | Self::Select(Row::All)
            | Self::Counts(_)
            | Self::CopyUsb(_)
            | Self::Effect(_)
            | Self::Theme(_)
            | Self::Profile(_)
            | Self::Quit => self.icon(),
        }
    }

    /// Does the action; the profile menu, reached only from the app menu, the palette and the
    /// keyboard, opens under the titlebar's left end ([`Anchor::home`]).
    pub(crate) fn run(
        self,
        lights: &mut Lights,
        window: &mut Window,
        cx: &mut Context<'_, Lights>,
    ) {
        match self {
            Self::Go(nav) => lights.go_to(nav, cx),
            Self::Toggle(side) => lights.toggle_dock(side, cx),
            Self::Palette => lights.open_finder(window, cx),
            Self::Settings => lights.open_settings(cx),
            Self::About => {
                lights.settings.turn_to(Category::About);
                lights.open_settings(cx);
                cx.notify();
            }
            Self::Motion => lights.toggle_motion(cx),
            Self::ProfileMenu => {
                lights.open_profile_menu(Anchor::home());
                cx.notify();
            }
            Self::Select(row) => lights.select(row, window, cx),
            Self::Counts(id) => lights.open_setup(id, window, cx),
            Self::CopyUsb(id) => {
                let usb = lights
                    .model
                    .read(cx)
                    .get(id)
                    .and_then(|device| device.hardware.as_ref())
                    .map(model::usb_id);
                if let Some(usb) = usb {
                    cx.write_to_clipboard(ClipboardItem::new_string(usb));
                }
            }
            Self::Effect(effect) => lights.apply_effect(effect, window, cx),
            Self::Theme(choice) => lights.choose_theme(choice, window, cx),
            Self::Profile(id) => lights.pick_profile(id, window, cx),
            Self::Quit => {
                lights.flush_prefs();
                cx.quit();
            }
        }
    }
}

/// Returns what the animation toggle says while the previews animate as `motion` says: what
/// choosing it does, so a menu or the palette never offers to reduce what is already reduced.
const fn motion_label(motion: Motion) -> &'static str {
    match motion {
        Motion::Full => "Reduce LED animation",
        Motion::Reduced => "Restore full LED animation",
    }
}

/// What the buttons of the strips show as on: where the user is and what is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lit {
    /// The navigation entry of the page shown.
    pub(crate) nav: Nav,
    /// Whether the sidebar shows.
    pub(crate) left: Shown,
    /// Whether the inspector shows.
    pub(crate) right: Shown,
    /// Whether the command palette is open.
    pub(crate) finder: Shown,
    /// Whether the profile menu is open.
    pub(crate) profile_menu: Shown,
    /// The settings window's category while it is open.
    pub(crate) settings: Option<Category>,
    /// How the previews animate.
    pub(crate) motion: Motion,
}

/// Returns the plain name of device `id`, or `None` when it is gone.
fn named(screen: &Lights, id: DeviceId, cx: &App) -> Option<String> {
    screen.model.read(cx).get(id).map(model::friendly_name)
}

/// Returns the actions of `device` itself, with the words its menu shows for each: open it,
/// set its LED counts when it has strips, copy its USB id when it has one.
pub(crate) fn of_device(device: &Device) -> impl Iterator<Item = (&'static str, Action)> {
    let id = device.id();
    [
        Some(("Open", Action::Select(Row::Device(id)))),
        model::has_strips(device).then_some(("Set LED counts", Action::Counts(id))),
        device
            .hardware
            .is_some()
            .then_some(("Copy USB id", Action::CopyUsb(id))),
    ]
    .into_iter()
    .flatten()
}

/// Returns every action the palette lists, with its words, in the table's order: the pages,
/// the docks, each device's own actions, each effect, each theme and each profile.
pub(crate) fn listed(screen: &Lights, cx: &App) -> Vec<(SharedString, Action)> {
    let devices = screen
        .model
        .read(cx)
        .devices()
        .iter()
        .flat_map(of_device)
        .map(|(_, action)| action);
    let themes = std::iter::once(Choice::System)
        .chain(screen.themes.iter().map(|(id, _)| Choice::Theme(id)))
        .map(Action::Theme);
    Action::plain()
        .filter(|action| !matches!(action, Action::Palette | Action::Quit))
        .chain(std::iter::once(Action::Select(Row::All)))
        .chain(devices)
        .chain(
            EffectKind::VARIANTS
                .iter()
                .map(|effect| Action::Effect(*effect)),
        )
        .chain(themes)
        .chain(screen.shelf.iter().map(|(id, _)| Action::Profile(id)))
        .chain(std::iter::once(Action::Quit))
        .filter_map(|action| Some((action.label(screen, cx)?.into(), action)))
        .collect()
}

/// Returns whether `keystroke` presses the shortcut `keys`, written as `Ctrl+Shift+P`: the
/// same key with exactly the same modifiers.
fn pressed(keys: &str, keystroke: &Keystroke) -> bool {
    let mut parts = keys.rsplit('+');
    let key = parts.next().map(str::to_lowercase);
    let held: Vec<&str> = parts.collect();
    let got = keystroke.modifiers;
    key.as_deref() == Some(keystroke.key.as_str())
        && held.contains(&"Ctrl") == got.control
        && held.contains(&"Alt") == got.alt
        && held.contains(&"Shift") == got.shift
        && !got.platform
        && !got.function
}

/// The most characters of a palette query looked at, so each keystroke's work is bounded.
pub(crate) const MAX_QUERY: usize = 64;

/// Returns how well `label` matches `query`, higher better, or `None` when it does not.
///
/// Every query character must appear in order, ignoring case; a match at a word's start or
/// right after the last one scores more.
pub(crate) fn score(label: &str, query: &str) -> Option<u32> {
    let mut score = 0_u32;
    let mut wanted = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .take(MAX_QUERY)
        .flat_map(char::to_lowercase)
        .peekable();
    let mut previous: Option<char> = None;
    let mut last_hit = false;
    for c in label.chars().flat_map(char::to_lowercase) {
        let Some(want) = wanted.peek() else {
            break;
        };
        if c == *want {
            let start = previous.is_none_or(|before| !before.is_alphanumeric());
            score = score
                .saturating_add(1)
                .saturating_add(if start { 8 } else { 0 })
                .saturating_add(if last_hit { 4 } else { 0 });
            wanted.next();
            last_hit = true;
        } else {
            last_hit = false;
        }
        previous = Some(c);
    }
    wanted.peek().is_none().then_some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the shortcuts: each page's and dock's, the palette's two, and a key with an
    /// extra or a missing modifier running nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn shortcuts_find_their_actions() {
        let key = |written: &'static str| Action::of_keystroke(&Keystroke::parse(written).unwrap());
        assert_eq!(key("ctrl-1"), Some(Action::Go(Nav::Devices)));
        assert_eq!(key("ctrl-3"), Some(Action::Go(Nav::Layout)));
        assert_eq!(key("ctrl-,"), Some(Action::Settings));
        assert_eq!(key("ctrl-4"), None);
        assert_eq!(key("ctrl-b"), Some(Action::Toggle(Side::Left)));
        assert_eq!(key("ctrl-alt-b"), Some(Action::Toggle(Side::Right)));
        assert_eq!(key("ctrl-shift-p"), Some(Action::Palette));
        assert_eq!(key("ctrl-k"), Some(Action::Palette));
        assert_eq!(key("ctrl-p"), None);
        assert_eq!(key("ctrl-shift-1"), None);
        assert_eq!(key("b"), None);
        assert_eq!(key("ctrl-5"), None);
    }

    /// Checks that every bound action has a shortcut and no two share one.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_shortcut_is_one_actions() {
        let all: Vec<&str> = Action::bound()
            .flat_map(|action| action.keys().iter().copied())
            .collect();
        assert_eq!(all.len(), 8);
        for (index, keys) in all.iter().enumerate() {
            assert!(
                all.iter().skip(index + 1).all(|other| other != keys),
                "{keys}"
            );
        }
        assert_eq!(Action::Go(Nav::Layout).shortcut(), Some("Ctrl+3"));
        assert_eq!(Action::Effect(EffectKind::Wave).shortcut(), None);
    }

    /// Checks that [`Action::plain`] lists every action that acts on nothing in particular.
    ///
    /// The match names every variant, so a new one must say which it is, and the examples
    /// hold one of each but a profile, whose id only a shelf hands out.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn plain_lists_every_command() {
        let plain: Vec<Action> = Action::plain().collect();
        let examples = [
            Action::Go(Nav::Effects),
            Action::Toggle(Side::Right),
            Action::Palette,
            Action::Settings,
            Action::About,
            Action::Motion,
            Action::ProfileMenu,
            Action::Select(Row::All),
            Action::Counts(DeviceId::new(1)),
            Action::CopyUsb(DeviceId::new(1)),
            Action::Effect(EffectKind::Wave),
            Action::Theme(Choice::System),
            Action::Quit,
        ];
        for action in examples {
            let listed = match action {
                Action::Go(_)
                | Action::Toggle(_)
                | Action::Palette
                | Action::Settings
                | Action::About
                | Action::Motion
                | Action::ProfileMenu
                | Action::Quit => true,
                Action::Select(_)
                | Action::Counts(_)
                | Action::CopyUsb(_)
                | Action::Effect(_)
                | Action::Theme(_)
                | Action::Profile(_) => false,
            };
            assert_eq!(plain.contains(&action), listed, "{action:?}");
        }
        assert_eq!(plain.len(), Nav::VARIANTS.len() + Side::VARIANTS.len() + 6);
    }

    /// Checks that every action with a shortcut is found by each of its shortcuts.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_shortcut_runs_its_action() {
        let found: Vec<(Action, &str)> = Action::plain()
            .flat_map(|action| action.keys().iter().map(move |keys| (action, *keys)))
            .collect();
        assert_eq!(found.len(), 8);
        for (action, keys) in found {
            let written: &'static str =
                Box::leak(keys.to_lowercase().replace('+', "-").into_boxed_str());
            let pressed = Keystroke::parse(written).unwrap();
            assert_eq!(Action::of_keystroke(&pressed), Some(action), "{keys}");
        }
    }

    /// Checks a device's own actions, which its menu and the palette both read: the hub opens
    /// and copies its USB id, the board also takes LED counts, the card only opens.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn devices_list_their_own_actions() {
        let list = crate::sample::devices().unwrap();
        let words = |id: u32| {
            of_device(list.get(DeviceId::new(id)).unwrap())
                .map(|(words, _)| words)
                .collect::<Vec<_>>()
        };
        assert_eq!(words(1), ["Open", "Copy USB id"]);
        assert_eq!(words(2), ["Open", "Set LED counts", "Copy USB id"]);
        assert_eq!(words(3), ["Open"]);
        let board: Vec<Action> = of_device(list.get(DeviceId::new(2)).unwrap())
            .map(|(_, action)| action)
            .collect();
        assert_eq!(
            board,
            [
                Action::Select(Row::Device(DeviceId::new(2))),
                Action::Counts(DeviceId::new(2)),
                Action::CopyUsb(DeviceId::new(2))
            ]
        );
    }

    /// Checks the theme switch's target: the built-in Light from a dark theme, Dark from a
    /// light one, named as the built-ins are.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_switch_crosses_between_dark_and_light() {
        let themes = crate::palette::Themes::new(crate::palette::built_in());
        let name = |base| {
            let Action::Theme(Choice::Theme(id)) = Action::theme_switch(base) else {
                return None;
            };
            themes.get(id).map(|theme| theme.name.to_string())
        };
        assert_eq!(name(Base::Dark).as_deref(), Some("Light"));
        assert_eq!(name(Base::Light).as_deref(), Some("Dark"));
    }

    /// Checks that the animation toggle says what choosing it does.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_animation_toggle_says_what_it_does() {
        assert_eq!(motion_label(Motion::Full), "Reduce LED animation");
        assert_eq!(motion_label(Motion::Reduced), "Restore full LED animation");
    }

    /// Checks which buttons show as on: the page shown, open panels and popovers, the settings
    /// window split between Settings and About by its category, and reduced animation.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn buttons_light_for_what_is_open() {
        let lit = Lit {
            nav: Nav::Effects,
            left: Shown::Open,
            right: Shown::Closed,
            finder: Shown::Closed,
            profile_menu: Shown::Open,
            settings: Some(Category::About),
            motion: Motion::Reduced,
        };
        let on: Vec<Action> = [
            Action::Go(Nav::Devices),
            Action::Go(Nav::Effects),
            Action::Toggle(Side::Left),
            Action::Toggle(Side::Right),
            Action::Palette,
            Action::ProfileMenu,
            Action::Settings,
            Action::About,
            Action::Motion,
            Action::Quit,
        ]
        .into_iter()
        .filter(|action| action.state(lit).is_selected())
        .collect();
        assert_eq!(
            on,
            [
                Action::Go(Nav::Effects),
                Action::Toggle(Side::Left),
                Action::ProfileMenu,
                Action::About,
                Action::Motion
            ]
        );
        let general = Lit {
            settings: Some(Category::General),
            ..lit
        };
        assert!(Action::Settings.state(general).is_selected());
        let appearance = Lit {
            settings: Some(Category::Appearance),
            ..lit
        };
        assert!(Action::Settings.state(appearance).is_selected());
        let closed = Lit {
            settings: None,
            ..lit
        };
        assert!(!Action::Settings.state(closed).is_selected());
        assert!(!Action::About.state(general).is_selected());
    }

    /// Checks the fuzzy match: letters in order match, a word start and a run score more, and
    /// letters out of order or missing do not match.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn queries_match_letters_in_order() {
        assert_eq!(score("Set effect: Rainbow", "rain"), Some(24));
        assert_eq!(score("Toggle sidebar", "ts"), Some(18));
        assert!(score("Go to Layout", "lay") > score("Toggle lighting dock", "lay"));
        assert_eq!(score("Theme: Light", "thx"), None);
        assert_eq!(score("Go to Effects", "sg"), None);
        assert_eq!(score("Anything", ""), Some(0));
        assert_eq!(
            score("Theme: LIGHT", "light"),
            score("Theme: Light", "LIGHT")
        );
    }
}
