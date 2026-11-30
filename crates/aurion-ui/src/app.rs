//! The app's root view and its state.
//!
//! The window is a docked workspace: the titlebar, the left dock with the navigation tabs and
//! the devices tree, the centre with its tabs, the right "Lighting" dock and the status bar.
//! This view owns the workspace's tabs and tree, the docks, the state of the lighting controls
//! and the layout drag, and shares the in-memory model with the live layer of [`crate::live`],
//! which paints the LEDs. It is drawn as a cached view: it rebuilds only when its state changes.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use aurion_core::{Rgb8, RoomPoint};
use aurion_proto::{Command, CommandError, Device, DeviceId, DeviceList, ProtoError, Status};
use gpui_kit::assets::IconName;
use gpui_kit::base::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    Render, Styled as _, Subscription, Window, WindowAppearance, div, px,
};

use crate::fade::{DOCK_FADE, End, Fade, Fades};
use crate::kit::gallery;
use crate::kit::input::Entry;
use crate::kit::select::SelectState;
use crate::lighting::{LEVELS, level, percent};
use crate::live::{self, Board};
use crate::model::{self, Accent, Pick};
use crate::pages::layout::{self, units};
use crate::palette::{self, Palette, Theme, pal};
use crate::setup::SetupForm;
use crate::workspace::{Direction, Doc, Row, Tabs, rows, step};
use crate::{centre, left, lists, right, sample, status, theme, titlebar};

/// What the app starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    /// The sample devices.
    Samples,
    /// No devices, until the user looks again; for reviewing the empty state.
    Empty,
    /// The sample devices behind the component kit's review page.
    Kit,
}

/// What the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    /// The workspace.
    Workspace,
    /// Every kit component in every state, for review.
    Kit,
}

/// Where the Lighting dock's changes go while a device is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApplyTo {
    /// The selected device.
    ThisDevice,
    /// Every device that is ready to light.
    AllDevices,
}

impl ApplyTo {
    /// Every choice with its words, in the order the "Apply to" select lists them.
    pub(crate) const ALL: [(&'static str, Self); 2] = [
        ("This device", Self::ThisDevice),
        ("All devices", Self::AllDevices),
    ];
}

/// The selects' states.
pub(crate) struct Selects {
    /// The theme choice in Settings.
    pub(crate) theme: SelectState,
    /// The Lighting dock's "Apply to" target.
    pub(crate) apply: SelectState,
    /// The effect choice in the Lighting dock, and on the kit page.
    pub(crate) effect: SelectState,
}

/// A navigation tab of the left dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nav {
    /// The devices tree.
    Devices,
    /// The effects.
    Effects,
    /// The devices' places on the layout canvas.
    Layout,
    /// The setting groups.
    Settings,
}

/// Where a navigation tab sits in the left dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// Under the fold button, with the other pages.
    Top,
    /// Pinned at the dock's bottom.
    Bottom,
}

/// The modifier every shortcut of the app is held with, as its key caps write it.
const CTRL: &str = "Ctrl+";
/// The shortcut that folds the left dock to its rail and opens it again.
pub(crate) const FOLD_KEYS: &str = "Ctrl+B";

/// Returns the key `keys` presses with [`CTRL`], lower case as GPUI names it.
fn key_of(keys: &str) -> Option<String> {
    keys.strip_prefix(CTRL).map(str::to_lowercase)
}

impl Nav {
    /// Every tab, in the order the dock shows them and their shortcuts number them.
    pub(crate) const ALL: [Self; 4] = [Self::Devices, Self::Effects, Self::Layout, Self::Settings];

    /// Returns the tab's name, icon, shortcut and place in the dock.
    const fn facts(self) -> (&'static str, IconName, &'static str, Place) {
        match self {
            Self::Devices => ("Devices", IconName::LayoutGrid, "Ctrl+1", Place::Top),
            Self::Effects => ("Effects", IconName::Sun, "Ctrl+2", Place::Top),
            Self::Layout => ("Layout", IconName::PanelsTopLeft, "Ctrl+3", Place::Top),
            Self::Settings => ("Settings", IconName::Settings, "Ctrl+4", Place::Bottom),
        }
    }

    /// Returns the tab's name.
    pub(crate) const fn name(self) -> &'static str {
        self.facts().0
    }

    /// Returns the tab's icon, which its page's tab in the centre shows too.
    pub(crate) const fn icon(self) -> IconName {
        self.facts().1
    }

    /// Returns the tab's shortcut, as its key cap writes it.
    pub(crate) const fn keys(self) -> &'static str {
        self.facts().2
    }

    /// Returns where the tab sits in the dock.
    pub(crate) const fn place(self) -> Place {
        self.facts().3
    }

    /// Returns the tab's position in [`Nav::ALL`], keying its row.
    pub(crate) fn index(self) -> u64 {
        Self::ALL
            .iter()
            .position(|nav| *nav == self)
            .and_then(|index| u64::try_from(index).ok())
            .unwrap_or(0)
    }

    /// Returns the tab whose shortcut presses `key` with [`CTRL`].
    pub(crate) fn of_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|nav| key_of(nav.keys()).is_some_and(|own| own == key))
    }
}

/// A side of the window with a dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// The left dock.
    Left,
    /// The right dock.
    Right,
}

/// Whether a dock shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The dock shows.
    Open,
    /// The dock is hidden.
    Closed,
}

impl Shown {
    /// Returns the other state.
    pub(crate) const fn toggled(self) -> Self {
        match self {
            Self::Open => Self::Closed,
            Self::Closed => Self::Open,
        }
    }
}

/// A dock's state: whether it shows, and its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dock {
    /// Whether it shows.
    pub(crate) shown: Shown,
    /// Its width while it shows.
    pub(crate) width: Pixels,
}

/// The tab of the right dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RightTab {
    /// The effect, colour and brightness controls.
    Lighting,
    /// The selected device's facts.
    Details,
}

impl RightTab {
    /// Every tab with its name, in the order the dock's header shows them.
    pub(crate) const ALL: [(&'static str, Self); 2] =
        [("Lighting", Self::Lighting), ("Details", Self::Details)];
}

/// How often the LED previews repaint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motion {
    /// Every frame the display shows.
    Full,
    /// At most 30 frames a second.
    Reduced,
}

/// The theme the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Follow the system's light or dark setting.
    System,
    /// One theme, by its index into [`Lights::themes`].
    Theme(usize),
}

/// A device being dragged on the layout canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drag {
    /// The device.
    id: DeviceId,
    /// Where the pointer was when the drag began, in window pixels.
    from_pointer: Point<Pixels>,
    /// Where the device was when the drag began, in layout units.
    from_place: RoomPoint,
}

/// The focus handles of the controls that take keys.
pub(crate) struct Focus {
    /// The devices tree: one stop, the arrows move its selection.
    pub(crate) tree: FocusHandle,
    /// The brightness slider.
    pub(crate) brightness: FocusHandle,
    /// The preset swatches, in [`theme::led_presets`] order.
    pub(crate) swatches: [FocusHandle; 9],
    /// The second colour's swatches, in [`theme::led_presets`] order.
    pub(crate) swatches2: [FocusHandle; 9],
    /// The step sliders, in [`LEVELS`] order.
    pub(crate) levels: [FocusHandle; 3],
}

/// The app's state.
pub(crate) struct Lights {
    /// The devices, shared with the live layer.
    pub(crate) model: Entity<DeviceList>,
    /// The slots the live layer paints, laid out afresh each time this view is drawn.
    pub(crate) live: Board,
    /// The left dock's navigation tab.
    pub(crate) nav: Nav,
    /// The open tabs in the centre.
    pub(crate) tabs: Tabs,
    /// The selected row of the devices tree; the right dock acts on it.
    pub(crate) row: Row,
    /// The devices whose zones show in the tree.
    pub(crate) expanded: HashSet<DeviceId>,
    /// The left dock.
    pub(crate) left: Dock,
    /// The right dock.
    pub(crate) right: Dock,
    /// The right dock's tab.
    pub(crate) right_tab: RightTab,
    /// The dock divider being dragged.
    resizing: Option<Side>,
    /// The accent of this frame: the selected lights' colour, worked out each render.
    pub(crate) accent: Rgb8,
    /// The themes on offer: the built-ins, then the user's.
    pub(crate) themes: Vec<Theme>,
    /// The theme chosen; held in memory only until the service stores settings.
    pub(crate) choice: Choice,
    /// The focus handles of the controls that take keys.
    pub(crate) focus: Focus,
    /// The brightness slider's state.
    pub(crate) brightness: Entity<SliderState>,
    /// The step sliders' states, in [`LEVELS`] order.
    pub(crate) levels: [Entity<SliderState>; 3],
    /// The hex colour input's state.
    pub(crate) hex: Entity<InputState>,
    /// Whether the hex input's last entry was taken.
    pub(crate) hex_entry: Entry,
    /// The LED count form, while it is shown.
    pub(crate) setup: Option<SetupForm>,
    /// The device being dragged on the layout canvas.
    drag: Option<Drag>,
    /// The device last dragged, drawn above the others.
    pub(crate) top: Option<DeviceId>,
    /// How often the previews repaint.
    pub(crate) motion: Motion,
    /// When the fades' clock started, read from GPUI's own clock.
    pub(crate) epoch: Instant,
    /// The time this view was last rendered, since [`Lights::epoch`].
    pub(crate) clock: Duration,
    /// The hover, focus and selection colour fades of the controls.
    pub(crate) fades: Fades,
    /// The left dock's fade between its rail and its full width.
    pub(crate) left_fade: Fade,
    /// What the window shows.
    pub(crate) page: Page,
    /// Where the Lighting dock's changes go while a device is selected.
    pub(crate) apply_to: ApplyTo,
    /// The selects' states.
    pub(crate) selects: Selects,
    /// The last command the model refused, shown in the status bar until one is taken.
    pub(crate) refusal: Option<CommandError>,
    /// The device whose menu is open, and where.
    pub(crate) menu: Option<(DeviceId, Point<Pixels>)>,
    /// The sliders, hex input, window visibility and appearance subscriptions, held for the
    /// app's life.
    _subscriptions: Vec<Subscription>,
}

/// Returns the device list the app starts with.
///
/// # Errors
///
/// [`ProtoError::DuplicateDevice`] if two sample devices were given one id, a bug.
pub(crate) fn devices(start: Start) -> Result<DeviceList, ProtoError> {
    match start {
        Start::Samples | Start::Kit => sample::devices(),
        Start::Empty => Ok(DeviceList::default()),
    }
}

/// Returns the devices of `list` that start expanded in the tree: those with several zones.
fn expanded_at_start(list: &DeviceList) -> HashSet<DeviceId> {
    list.devices()
        .iter()
        .filter(|device| device.zones().len() > 1)
        .map(Device::id)
        .collect()
}

/// Returns the value a slider event carries, for a change or a release.
const fn slid(event: &SliderEvent) -> f32 {
    let (SliderEvent::Change(SliderValue::Single(value))
    | SliderEvent::Release(SliderValue::Single(value))) = event
    else {
        return f32::NAN;
    };
    *value
}

/// Returns the subscriptions the app holds for its life: the brightness and step sliders, the
/// hex input, and the window's visibility and appearance.
fn subscriptions(
    brightness: &Entity<SliderState>,
    levels: &[Entity<SliderState>; 3],
    hex: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<'_, Lights>,
) -> Vec<Subscription> {
    let mut held = vec![
        cx.subscribe_in(brightness, window, |this, _, event: &SliderEvent, _, cx| {
            let value = slid(event);
            if !value.is_nan() {
                this.set_brightness(percent(value), cx);
            }
        }),
        cx.subscribe_in(hex, window, |this, _, event: &InputEvent, win, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_hex(win, cx);
            }
        }),
        cx.observe_window_visibility(window, |_, _, _, cx| cx.notify()),
        cx.observe_window_appearance(window, |this, win, cx| this.apply_theme(win, cx)),
    ];
    for (id, slider) in LEVELS.into_iter().zip(levels) {
        held.push(cx.subscribe_in(
            slider,
            window,
            move |this, _, event: &SliderEvent, _, cx| {
                if let Some(value) = level(id, slid(event)) {
                    this.set_param(id, value, cx);
                }
            },
        ));
    }
    held
}

impl Lights {
    /// Returns the app over `model`, laying out its live colours on `live`, with `All lights`
    /// open and the tree focused.
    pub(crate) fn new(
        (model, live): (Entity<DeviceList>, Board),
        themes: Vec<Theme>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let brightness = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.));
        let levels = LEVELS.map(|_| {
            cx.new(|_| {
                SliderState::new()
                    .min(f32::from(aurion_core::Speed::MIN))
                    .max(f32::from(aurion_core::Speed::MAX))
                    .step(1.)
            })
        });
        let hex = cx.new(|cx| InputState::new(window, cx).placeholder("#RRGGBB"));
        let subscriptions = subscriptions(&brightness, &levels, &hex, window, cx);
        let handle = |app: &mut Context<'_, Self>| app.focus_handle().tab_stop(true);
        let focus = Focus {
            tree: handle(cx),
            brightness: handle(cx),
            swatches: theme::led_presets().map(|_| handle(cx)),
            swatches2: theme::led_presets().map(|_| handle(cx)),
            levels: LEVELS.map(|_| handle(cx)),
        };
        window.focus(&focus.tree, cx);
        let dock = |(width, _, _): (f32, f32, f32)| Dock {
            shown: Shown::Open,
            width: px(width),
        };
        let mut screen = Self {
            expanded: expanded_at_start(model.read(cx)),
            model,
            live,
            nav: Nav::Devices,
            tabs: Tabs::default(),
            row: Row::All,
            left: dock(theme::LEFT_DOCK),
            right: dock(theme::RIGHT_DOCK),
            right_tab: RightTab::Lighting,
            resizing: None,
            accent: palette::rgb8(palette::DARK.accent),
            themes,
            choice: Choice::Theme(0),
            focus,
            brightness,
            levels,
            hex,
            hex_entry: Entry::Fine,
            setup: None,
            drag: None,
            top: None,
            motion: Motion::Full,
            epoch: cx.background_executor().now(),
            clock: Duration::ZERO,
            fades: Fades::default(),
            left_fade: Fade::settled(End::High),
            page: Page::Workspace,
            apply_to: ApplyTo::ThisDevice,
            selects: Selects {
                theme: SelectState::new(cx.focus_handle().tab_stop(true)),
                apply: SelectState::new(cx.focus_handle().tab_stop(true)),
                effect: SelectState::new(cx.focus_handle().tab_stop(true)),
            },
            menu: None,
            refusal: None,
            _subscriptions: subscriptions,
        };
        screen.select(Row::All, window, cx);
        screen.apply_theme(window, cx);
        screen
    }

    /// Returns the palette the choice gives in `window`: the chosen theme's, or for the
    /// system choice "Dark" or "Light" as the window's appearance says.
    fn chosen_palette(&self, window: &Window) -> Palette {
        match self.choice {
            Choice::System => match window.appearance() {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => palette::DARK,
                WindowAppearance::Light | WindowAppearance::VibrantLight => palette::LIGHT,
            },
            Choice::Theme(index) => self
                .themes
                .get(index)
                .map_or(palette::DARK, |theme| theme.palette),
        }
    }

    /// Makes the chosen theme's palette the active one.
    fn apply_theme(&self, window: &Window, cx: &mut Context<'_, Self>) {
        theme::use_palette(&self.chosen_palette(window), cx);
        cx.notify();
    }

    /// Chooses `choice` as the theme, and shows it at once.
    pub(crate) fn choose_theme(
        &mut self,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.choice = choice;
        self.apply_theme(window, cx);
    }

    /// Returns what the lighting controls act on: the selected tree row's device, or all.
    pub(crate) const fn pick(&self) -> Pick {
        self.row.pick()
    }

    /// Replaces the devices with the sample devices, as a search that found them would.
    pub(crate) fn look_again(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Ok(list) = sample::devices() else {
            return;
        };
        self.expanded = expanded_at_start(&list);
        self.model.update(cx, |model, _| *model = list);
        self.select(Row::All, window, cx);
    }

    /// Shows navigation tab `nav` in the left dock.
    pub(crate) fn show_nav(&mut self, nav: Nav, cx: &mut Context<'_, Self>) {
        self.nav = nav;
        cx.notify();
    }

    /// Goes to navigation tab `nav`: shows its list, opening the left dock from its rail for
    /// the devices and effects lists, and opens the effects, layout and settings pages.
    pub(crate) fn go_to(&mut self, nav: Nav, cx: &mut Context<'_, Self>) {
        self.show_nav(nav, cx);
        match nav {
            Nav::Devices | Nav::Effects => {
                if self.left.shown == Shown::Closed {
                    self.toggle_dock(Side::Left, cx);
                }
                if nav == Nav::Effects {
                    self.open_doc(Doc::Effects, cx);
                }
            }
            Nav::Layout => self.open_doc(Doc::Layout, cx),
            Nav::Settings => self.open_doc(Doc::Settings, cx),
        }
    }

    /// Opens or focuses `doc` in the centre.
    pub(crate) fn open_doc(&mut self, doc: Doc, cx: &mut Context<'_, Self>) {
        self.tabs.open(doc);
        cx.notify();
    }

    /// Closes centre tab `index`; the tree follows the tab that becomes active.
    pub(crate) fn close_doc(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.tabs.close(index);
        self.follow_tab(window, cx);
        cx.notify();
    }

    /// Goes back (`Direction::Up`) or forward through the tabs shown; the tree follows.
    pub(crate) fn walk_history(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let moved = match direction {
            Direction::Up => self.tabs.go_back(),
            Direction::Down => self.tabs.go_forward(),
        };
        if moved {
            self.follow_tab(window, cx);
            cx.notify();
        }
    }

    /// Selects the tree row the active tab shows, so the docks never act on lights other than
    /// the stage's.
    fn follow_tab(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let row = self.row.following(self.tabs.active());
        if row != self.row {
            self.select(row, window, cx);
        }
    }

    /// Selects tree row `row`, opens its device's tab, and shows its lighting in the right dock;
    /// a device that needs setup opens the LED count form.
    pub(crate) fn select(&mut self, row: Row, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.row = row;
        self.apply_to = ApplyTo::ThisDevice;
        let pick = row.pick();
        self.tabs.open(Doc::Lights(pick));
        let pending = match pick {
            Pick::All => None,
            Pick::Device(id) => {
                self.model
                    .read(cx)
                    .get(id)
                    .and_then(|device| match device.status() {
                        Status::NeedsSetup => Some(id),
                        Status::Ready | Status::Unsupported => None,
                    })
            }
        };
        self.setup = pending.map(|id| SetupForm::new(self, id, window, cx));
        self.sync_controls(window, cx);
        cx.notify();
    }

    /// Toggles whether device `id`'s zones show in the tree.
    pub(crate) fn toggle(&mut self, id: DeviceId, cx: &mut Context<'_, Self>) {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
        }
        cx.notify();
    }

    /// Opens or closes the dock on `side`; the left dock closes to its rail, over
    /// [`DOCK_FADE`].
    pub(crate) fn toggle_dock(&mut self, side: Side, cx: &mut Context<'_, Self>) {
        match side {
            Side::Left => {
                self.left.shown = self.left.shown.toggled();
                let end = match self.left.shown {
                    Shown::Open => End::High,
                    Shown::Closed => End::Low,
                };
                let now = cx.background_executor().now();
                let clock = now.saturating_duration_since(self.epoch);
                self.left_fade.turn(end, clock, DOCK_FADE);
            }
            Side::Right => self.right.shown = self.right.shown.toggled(),
        }
        cx.notify();
    }

    /// Shows `tab` in the right dock, opening the dock.
    pub(crate) fn show_right_tab(&mut self, tab: RightTab, cx: &mut Context<'_, Self>) {
        self.right_tab = tab;
        self.right.shown = Shown::Open;
        cx.notify();
    }

    /// Starts dragging the divider of the dock on `side`.
    pub(crate) fn start_resize(&mut self, side: Side, cx: &mut Context<'_, Self>) {
        self.resizing = Some(side);
        cx.notify();
    }

    /// Follows the pointer at `x` while a divider or a layout device is dragged.
    fn on_move(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<'_, Self>) {
        let x = f32::from(event.position.x);
        match self.resizing {
            Some(Side::Left) => {
                let (_, least, most) = theme::LEFT_DOCK;
                self.left.width = px(x.clamp(least, most).round());
                cx.notify();
            }
            Some(Side::Right) => {
                let (_, least, most) = theme::RIGHT_DOCK;
                let width = f32::from(window.viewport_size().width) - x;
                self.right.width = px(width.clamp(least, most).round());
                cx.notify();
            }
            None => {
                let scale = layout::fit(centre::body(self, window)).scale;
                self.move_drag(event.position, scale, cx);
            }
        }
    }

    /// Ends a divider or layout drag.
    fn on_release(&mut self, cx: &mut Context<'_, Self>) {
        if self.resizing.take().is_some() || self.drag.take().is_some() {
            cx.notify();
        }
    }

    /// Applies `command` to the model, the one way any view changes it, and repaints.
    ///
    /// # Errors
    ///
    /// The model's [`CommandError`] when it refuses the command, which then changes nothing.
    pub(crate) fn apply(
        &self,
        command: &Command,
        cx: &mut Context<'_, Self>,
    ) -> Result<(), CommandError> {
        let applied = self.model.update(cx, |list, _| list.apply(command));
        cx.notify();
        applied
    }

    /// Selects device `id` and opens its LED count form, holding its current counts.
    pub(crate) fn open_setup(
        &mut self,
        id: DeviceId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.row.pick() != Pick::Device(id) {
            self.select(Row::Device(id), window, cx);
        }
        self.tabs.open(Doc::Lights(Pick::Device(id)));
        self.setup = Some(SetupForm::new(self, id, window, cx));
        cx.notify();
    }

    /// Saves the LED count form when every entry is in range; otherwise marks the entries
    /// that are not and changes nothing.
    pub(crate) fn save_counts(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(form) = self.setup.as_mut() else {
            return;
        };
        let Some(counts) = form.counts(cx) else {
            cx.notify();
            return;
        };
        let id = form.device();
        let saved = self.apply(&Command::SetStripCounts { device: id, counts }, cx);
        match saved {
            Ok(()) => {
                self.setup = None;
                self.sync_controls(window, cx);
            }
            Err(CommandError::UnknownDevice(_) | CommandError::NotDrivable(_)) => {
                self.setup = None;
            }
            Err(
                CommandError::TooManyLeds { .. }
                | CommandError::StripCountMismatch { .. }
                | CommandError::CountsNotSet(_)
                | CommandError::Param(_),
            ) => {
                if let Some(open) = self.setup.as_mut() {
                    open.refuse_all();
                }
            }
        }
        cx.notify();
    }

    /// Turns reduced LED animation on or off.
    pub(crate) fn toggle_motion(&mut self, cx: &mut Context<'_, Self>) {
        self.motion = match self.motion {
            Motion::Full => Motion::Reduced,
            Motion::Reduced => Motion::Full,
        };
        cx.notify();
    }

    /// Starts dragging device `id` on the layout canvas, the pointer at `pointer`.
    pub(crate) fn start_drag(
        &mut self,
        id: DeviceId,
        pointer: Point<Pixels>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(from_place) = self.model.read(cx).get(id).and_then(Device::place) else {
            return;
        };
        self.top = Some(id);
        self.drag = Some(Drag {
            id,
            from_pointer: pointer,
            from_place,
        });
        cx.notify();
    }

    /// Moves the dragged device with the pointer, now at `pointer`, on a canvas drawn at
    /// `scale` pixels a unit; the model keeps it inside the layout space.
    fn move_drag(&mut self, pointer: Point<Pixels>, scale: f32, cx: &mut Context<'_, Self>) {
        let Some(drag) = self.drag else {
            return;
        };
        let moved = pointer - drag.from_pointer;
        let at = RoomPoint::new(
            drag.from_place.x.saturating_add(units(moved.x / scale)),
            drag.from_place.y.saturating_add(units(moved.y / scale)),
        );
        let device = drag.id;
        if let Err(refusal) = self.apply(&Command::SetLayoutPosition { device, at }, cx) {
            self.drag = None;
            self.refusal = Some(refusal);
        }
    }

    /// Handles the app's shortcuts: each navigation tab's shows its tab, and [`FOLD_KEYS`]
    /// opens or closes the left dock.
    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<'_, Self>) {
        if !event.keystroke.modifiers.control {
            return;
        }
        let key = event.keystroke.key.as_str();
        if key_of(FOLD_KEYS).is_some_and(|fold| fold == key) {
            self.toggle_dock(Side::Left, cx);
        } else if let Some(nav) = Nav::of_key(key) {
            self.go_to(nav, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    /// Handles the tree's keys: Up and Down move the selection, Right and Left expand and
    /// collapse a device, and Left on a zone goes to its device.
    pub(crate) fn on_tree_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let shown = rows(self.model.read(cx), &self.expanded);
        let next = match (event.keystroke.key.as_str(), self.row) {
            ("up", row) => Some(step(&shown, row, Direction::Up)),
            ("down", row) => Some(step(&shown, row, Direction::Down)),
            ("right", Row::Device(id)) if !self.expanded.contains(&id) => {
                self.toggle(id, cx);
                None
            }
            ("left", Row::Device(id)) if self.expanded.contains(&id) => {
                self.toggle(id, cx);
                None
            }
            ("left", Row::Zone(id, _)) => Some(Row::Device(id)),
            _ => return,
        };
        if let Some(row) = next {
            self.select(row, window, cx);
        }
        cx.stop_propagation();
    }

    /// Handles the swatches' keys: Left and Right move focus to the previous or next preset.
    pub(crate) fn on_swatch_key(
        &self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(at) = self
            .focus
            .swatches
            .iter()
            .position(|handle| handle.is_focused(window))
        else {
            return;
        };
        let next = match event.keystroke.key.as_str() {
            "right" => at.saturating_add(1),
            "left" => at.saturating_sub(1),
            _ => return,
        };
        if let Some(handle) = self.focus.swatches.get(next) {
            window.focus(handle, cx);
        }
        cx.stop_propagation();
    }
}

impl Render for Lights {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        live::clear(&self.live);
        self.clock = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.epoch);
        let palette = *pal(cx);
        self.accent = match model::accent(self.model.read(cx), self.pick()) {
            Accent::Lit(colour) => {
                palette::readable(colour, palette::rgb8(palette.center), palette.base)
            }
            Accent::Many => palette::rgb8(palette.text),
            Accent::Unlit => palette::rgb8(palette.accent),
        };
        let root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal(cx).center)
            .font_family(cx.theme().font_family.clone())
            .text_color(pal(cx).text)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.on_key(event, cx)))
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, win, cx| this.on_move(event, win, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.on_release(cx)),
            )
            .child(titlebar::titlebar(self, window, cx))
            .child(match self.page {
                Page::Workspace => div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(left::dock(self, cx))
                    .child(centre::centre(self, window, cx))
                    .children(right::dock(self, window, cx).into_iter().flatten()),
                Page::Kit => gallery::page(self, window, cx),
            })
            .child(status::bar(self, cx))
            .children(lists::device_menu(self, cx));
        if self.fades.take_moving() || self.left_fade.moving(self.clock, DOCK_FADE) {
            window.request_animation_frame();
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the navigation table: each tab sits at its place in [`Nav::ALL`] once, its
    /// shortcut leads back to it, and the fold key is no tab's.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_tab_is_listed_once_with_its_shortcut() {
        let position = |nav: Nav| match nav {
            Nav::Devices => 0,
            Nav::Effects => 1,
            Nav::Layout => 2,
            Nav::Settings => 3,
        };
        for (index, nav) in Nav::ALL.into_iter().enumerate() {
            assert_eq!(position(nav), index);
            assert_eq!(Nav::of_key(&(index + 1).to_string()), Some(nav));
        }
        assert_eq!(Nav::Settings.keys(), "Ctrl+4");
        assert_eq!(key_of(FOLD_KEYS).as_deref(), Some("b"));
        assert_eq!(Nav::of_key("b"), None);
        assert_eq!(Nav::of_key("5"), None);
    }

    /// Checks the right dock's tabs and the "Apply to" choices: each listed once, in order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn dock_choices_are_listed_once() {
        let tab = |tab: RightTab| match tab {
            RightTab::Lighting => 0,
            RightTab::Details => 1,
        };
        for (index, (_, each)) in RightTab::ALL.into_iter().enumerate() {
            assert_eq!(tab(each), index);
        }
        let target = |target: ApplyTo| match target {
            ApplyTo::ThisDevice => 0,
            ApplyTo::AllDevices => 1,
        };
        for (index, (_, each)) in ApplyTo::ALL.into_iter().enumerate() {
            assert_eq!(target(each), index);
        }
    }
}
