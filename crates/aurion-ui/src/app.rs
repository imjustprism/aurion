//! The app's root view and its state.
//!
//! The window is a docked workspace: the titlebar, the left dock with the navigation tabs and
//! the devices tree, the centre with its tabs, the right "Lighting" dock and the status bar.
//! This view owns the in-memory model, the workspace's tabs and tree, the docks, the state of
//! the lighting controls, the layout positions and the preview clock.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use aurion_core::Rgb8;
use aurion_proto::{Brightness, DeviceId, DeviceList, Effect, Lighting, ProtoError, Status};
use gpui_kit::base::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    Render, Styled as _, Subscription, Task, Window, WindowAppearance, div, px,
};

use crate::fade::{DOCK_FADE, End, Fade, Fades};
use crate::kit::gallery;
use crate::kit::input::Entry;
use crate::kit::select::SelectState;
use crate::model::{self, Accent, Pick, Shared, Together, together};
use crate::palette::{self, Palette, Theme, pal};
use crate::setup::SetupForm;
use crate::workspace::{Direction, Doc, Row, Tabs, rows, step};
use crate::{centre, colour, left, lists, right, sample, sample_effects, status, theme, titlebar};

/// The gap between frames when LED animation is reduced: 30 frames a second.
const REDUCED_FRAME: Duration = Duration::from_millis(33);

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

/// The selects' states.
pub(crate) struct Selects {
    /// The theme choice in Settings.
    pub(crate) theme: SelectState,
    /// The Lighting dock's "Apply to" target.
    pub(crate) apply: SelectState,
    /// The effect choice on the kit page.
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

impl Nav {
    /// Returns the tab's name.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Devices => "Devices",
            Self::Effects => "Effects",
            Self::Layout => "Layout",
            Self::Settings => "Settings",
        }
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
    /// Where the device was when the drag began, in canvas pixels.
    from_position: Point<Pixels>,
}

/// The focus handles of the controls that take keys.
pub(crate) struct Focus {
    /// The devices tree: one stop, the arrows move its selection.
    pub(crate) tree: FocusHandle,
    /// The brightness slider.
    pub(crate) brightness: FocusHandle,
    /// The preset swatches, in [`theme::led_presets`] order.
    pub(crate) swatches: [FocusHandle; 9],
}

/// The app's state.
pub(crate) struct Lights {
    /// The devices, shared with the LED painters.
    pub(crate) model: Entity<DeviceList>,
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
    /// The hex colour input's state.
    pub(crate) hex: Entity<InputState>,
    /// Whether the hex input's last entry was taken.
    pub(crate) hex_entry: Entry,
    /// The LED count form, while it is shown.
    pub(crate) setup: Option<SetupForm>,
    /// Where each device sits on the layout canvas, top-left corner in canvas pixels.
    pub(crate) positions: std::collections::HashMap<DeviceId, Point<Pixels>>,
    /// The device being dragged on the layout canvas.
    drag: Option<Drag>,
    /// The device last dragged, drawn above the others.
    pub(crate) top: Option<DeviceId>,
    /// How often the previews repaint.
    pub(crate) motion: Motion,
    /// The pending frame when motion is reduced.
    frame: Option<Task<()>>,
    /// When the last frame was drawn, and the smoothed frames per second, while animating.
    pub(crate) pace: (Option<Instant>, Option<f32>),
    /// When the preview clock started, read from GPUI's own clock.
    pub(crate) epoch: Instant,
    /// The time of the frame being rendered, since [`Lights::epoch`].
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
    /// The device whose menu is open, and where.
    pub(crate) menu: Option<(DeviceId, Point<Pixels>)>,
    /// The slider, hex input, window visibility and appearance subscriptions, held for the
    /// app's life.
    _subscriptions: [Subscription; 4],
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

/// Returns where each device of `list` starts on the layout canvas: stacked down the left.
pub(crate) fn default_positions(
    list: &DeviceList,
) -> std::collections::HashMap<DeviceId, Point<Pixels>> {
    list.devices()
        .iter()
        .zip(0_u16..)
        .map(|(device, row)| {
            let top =
                crate::pages::layout::FIRST_TOP + crate::pages::layout::SPACING * f32::from(row);
            (
                device.id(),
                Point::new(crate::pages::layout::FIRST_LEFT, top),
            )
        })
        .collect()
}

/// Returns the devices of `list` that start expanded in the tree: those with several zones.
fn expanded_at_start(list: &DeviceList) -> HashSet<DeviceId> {
    list.devices()
        .iter()
        .filter(|device| device.zones().len() > 1)
        .map(aurion_proto::Device::id)
        .collect()
}

/// Returns the brightness at slider value `value`: the largest whole percent not above it,
/// held to `0..=100`.
pub(crate) fn percent(value: f32) -> Brightness {
    let whole = (0..=100_u8)
        .rev()
        .find(|step| f32::from(*step) <= value)
        .unwrap_or(0);
    Brightness::new(whole).unwrap_or(Brightness::FULL)
}

impl Lights {
    /// Returns the app over `list`, with `All lights` open and the tree focused.
    pub(crate) fn new(
        list: DeviceList,
        themes: Vec<Theme>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let brightness = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.));
        let hex = cx.new(|cx| InputState::new(window, cx).placeholder("#RRGGBB"));
        let subscriptions = [
            cx.subscribe_in(
                &brightness,
                window,
                |this, _, event: &SliderEvent, _, cx| {
                    let (SliderEvent::Change(SliderValue::Single(value))
                    | SliderEvent::Release(SliderValue::Single(value))) = event
                    else {
                        return;
                    };
                    this.set_brightness(percent(*value), cx);
                },
            ),
            cx.subscribe_in(&hex, window, |this, _, event: &InputEvent, win, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_hex(win, cx);
                }
            }),
            cx.observe_window_visibility(window, |_, _, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |this, win, cx| this.apply_theme(win, cx)),
        ];
        let focus = Focus {
            tree: cx.focus_handle().tab_stop(true),
            brightness: cx.focus_handle().tab_stop(true),
            swatches: theme::led_presets().map(|_| cx.focus_handle().tab_stop(true)),
        };
        window.focus(&focus.tree, cx);
        let dock = |(width, _, _): (f32, f32, f32)| Dock {
            shown: Shown::Open,
            width: px(width),
        };
        let mut screen = Self {
            positions: default_positions(&list),
            expanded: expanded_at_start(&list),
            model: cx.new(|_| list),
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
            hex,
            hex_entry: Entry::Fine,
            setup: None,
            drag: None,
            top: None,
            motion: Motion::Full,
            frame: None,
            pace: (None, None),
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

    /// Chooses option `index` of the theme select: System, then each theme.
    pub(crate) fn choose_theme_at(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let choice = index.checked_sub(1).map_or(Choice::System, Choice::Theme);
        self.choose_theme(choice, window, cx);
    }

    /// Sends the Lighting dock's changes to option `index` of [`right::APPLY_TO`]; choosing
    /// every device gives them the selected device's lighting first.
    pub(crate) fn set_apply_to(
        &mut self,
        index: usize,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some((_, target)) = right::APPLY_TO.get(index) else {
            return;
        };
        self.apply_to = *target;
        match target {
            ApplyTo::ThisDevice => {}
            ApplyTo::AllDevices => self.apply_to_all(cx),
        }
        cx.notify();
    }

    /// Returns where the Lighting dock's changes go: the selection, or every device when a
    /// device is selected and [`ApplyTo::AllDevices`] is chosen.
    const fn target(&self) -> Pick {
        match (self.pick(), self.apply_to) {
            (Pick::Device(_), ApplyTo::AllDevices) | (Pick::All, _) => Pick::All,
            (Pick::Device(id), ApplyTo::ThisDevice) => Pick::Device(id),
        }
    }

    /// Chooses `choice` as the theme, and shows it at once.
    pub(crate) fn choose_theme(
        &mut self,
        choice: Choice,
        window: &Window,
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
        self.positions = default_positions(&list);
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
    /// the devices and effects lists, and opens the layout and settings pages.
    pub(crate) fn go_to(&mut self, nav: Nav, cx: &mut Context<'_, Self>) {
        self.show_nav(nav, cx);
        match nav {
            Nav::Devices | Nav::Effects => {
                if self.left.shown == Shown::Closed {
                    self.toggle_dock(Side::Left, cx);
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

    /// Closes centre tab `index`.
    pub(crate) fn close_doc(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        self.tabs.close(index);
        cx.notify();
    }

    /// Goes back (`Direction::Up`) or forward through the tabs shown.
    pub(crate) fn walk_history(&mut self, direction: Direction, cx: &mut Context<'_, Self>) {
        let moved = match direction {
            Direction::Up => self.tabs.go_back(),
            Direction::Down => self.tabs.go_forward(),
        };
        if moved {
            cx.notify();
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
            Pick::Device(id) => self
                .model
                .read(cx)
                .get(id)
                .filter(|device| device.status() == Status::NeedsSetup)
                .map(aurion_proto::Device::id),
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
            None => self.move_drag(event.position, cx),
        }
    }

    /// Ends a divider or layout drag.
    fn on_release(&mut self, cx: &mut Context<'_, Self>) {
        if self.resizing.take().is_some() || self.drag.take().is_some() {
            cx.notify();
        }
    }

    /// Opens the LED count form for device `id`, holding its current counts.
    pub(crate) fn open_setup(
        &mut self,
        id: DeviceId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.setup = Some(SetupForm::new(self, id, window, cx));
        self.tabs.open(Doc::Lights(Pick::Device(id)));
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
        let saved = self.model.update(cx, |list, _| {
            list.get_mut(id)
                .map(|device| device.set_strip_counts(&counts))
        });
        match saved {
            Some(Ok(())) => {
                self.setup = None;
                self.sync_controls(window, cx);
            }
            Some(Err(_)) => {
                if let Some(open) = self.setup.as_mut() {
                    open.refuse_all();
                }
            }
            None => self.setup = None,
        }
        cx.notify();
    }

    /// Returns the lighting the selected row shows: one device's, or what the ready devices
    /// share.
    pub(crate) fn shown(&self, cx: &Context<'_, Self>) -> Together {
        let list = self.model.read(cx);
        match self.pick() {
            Pick::All => together(list),
            Pick::Device(id) => {
                let lighting = list.get(id).and_then(aurion_proto::Device::lighting);
                Together {
                    effect: lighting.map_or(Shared::None, |lighting| Shared::Same(lighting.effect)),
                    colour: lighting.map_or(Shared::None, |lighting| Shared::Same(lighting.colour)),
                    brightness: lighting
                        .map_or(Shared::None, |lighting| Shared::Same(lighting.brightness)),
                    mean: lighting.map(|lighting| lighting.brightness),
                }
            }
        }
    }

    /// Shows the selected row's brightness on the slider and its colour in the hex input.
    fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let shown = self.shown(cx);
        let level = f32::from(shown.mean.map_or(100, Brightness::percent));
        self.brightness
            .update(cx, |slider, cx| slider.set_value(level, window, cx));
        let text = match shown.colour {
            Shared::Same(colour) => colour::to_hex(colour),
            Shared::None | Shared::Mixed => String::new(),
        };
        self.hex
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.hex_entry = Entry::Fine;
    }

    /// Changes the lighting of `target` with `edit`: one device, or every ready device for
    /// `All lights`. The stage shows it next frame.
    fn edit(&self, target: Pick, cx: &mut Context<'_, Self>, edit: impl Fn(&mut Lighting)) {
        self.model.update(cx, |list, _| {
            for device in list.devices_mut() {
                let chosen = match target {
                    Pick::All => device.status() == Status::Ready,
                    Pick::Device(id) => device.id() == id,
                };
                if let Some(lighting) = device.lighting_mut().filter(|_| chosen) {
                    edit(lighting);
                }
            }
        });
        cx.notify();
    }

    /// Applies `effect` to the selected row.
    pub(crate) fn apply_effect(&self, effect: Effect, cx: &mut Context<'_, Self>) {
        self.edit(self.target(), cx, |lighting| lighting.effect = effect);
    }

    /// Applies `effect` to every device that is ready to light.
    pub(crate) fn apply_effect_to_all(&self, effect: Effect, cx: &mut Context<'_, Self>) {
        self.edit(Pick::All, cx, |lighting| lighting.effect = effect);
    }

    /// Applies the selected device's whole lighting to every device that is ready to light.
    pub(crate) fn apply_to_all(&self, cx: &mut Context<'_, Self>) {
        let Pick::Device(id) = self.pick() else {
            return;
        };
        let Some(lighting) = self
            .model
            .read(cx)
            .get(id)
            .and_then(aurion_proto::Device::lighting)
        else {
            return;
        };
        self.edit(Pick::All, cx, |each| *each = lighting);
    }

    /// Applies `colour` to the selected row and shows it in the hex input.
    pub(crate) fn apply_colour(
        &mut self,
        colour: Rgb8,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.edit(self.target(), cx, |lighting| lighting.colour = colour);
        self.hex.update(cx, |input, cx| {
            input.set_value(colour::to_hex(colour), window, cx);
        });
        self.hex_entry = Entry::Fine;
    }

    /// Applies the fully saturated colour at `hue` turns around the wheel, red at 0.
    pub(crate) fn set_hue(&mut self, hue: f32, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.apply_colour(colour::from_hue(hue), window, cx);
    }

    /// Applies `level` to the selected row.
    fn set_brightness(&self, level: Brightness, cx: &mut Context<'_, Self>) {
        self.edit(self.target(), cx, |lighting| lighting.brightness = level);
    }

    /// Applies the colour typed in the hex input, or marks the entry when it is not one.
    fn commit_hex(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let text = self.hex.read(cx).value();
        if text.trim().is_empty() {
            self.hex_entry = Entry::Fine;
        } else if let Some(colour) = colour::from_hex(&text) {
            self.apply_colour(colour, window, cx);
        } else {
            self.hex_entry = Entry::Refused;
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
        let Some(from_position) = self.positions.get(&id).copied() else {
            return;
        };
        self.top = Some(id);
        self.drag = Some(Drag {
            id,
            from_pointer: pointer,
            from_position,
        });
        cx.notify();
    }

    /// Moves the dragged device with the pointer, now at `pointer`, keeping it on the canvas.
    fn move_drag(&mut self, pointer: Point<Pixels>, cx: &mut Context<'_, Self>) {
        let Some(drag) = self.drag else {
            return;
        };
        let moved = drag.from_position + (pointer - drag.from_pointer);
        let kept = Point::new(
            moved.x.max(Pixels::ZERO).round(),
            moved.y.max(Pixels::ZERO).round(),
        );
        self.positions.insert(drag.id, kept);
        cx.notify();
    }

    /// Handles the app's shortcuts: Ctrl with 1 to 4 shows a navigation tab, and Ctrl+B
    /// opens or closes the left dock.
    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<'_, Self>) {
        if !event.keystroke.modifiers.control {
            return;
        }
        let nav = match event.keystroke.key.as_str() {
            "b" => {
                self.toggle_dock(Side::Left, cx);
                cx.stop_propagation();
                return;
            }
            "1" => Nav::Devices,
            "2" => Nav::Effects,
            "3" => Nav::Layout,
            "4" => Nav::Settings,
            _ => return,
        };
        self.go_to(nav, cx);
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

    /// Handles Shift with Left or Right on the slider: moves brightness by ten.
    pub(crate) fn on_brightness_key(
        &self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !event.keystroke.modifiers.shift {
            return;
        }
        let step = match event.keystroke.key.as_str() {
            "right" => 10.,
            "left" => -10.,
            _ => return,
        };
        let level = percent(self.brightness.read(cx).value().end() + step);
        self.brightness.update(cx, |slider, cx| {
            slider.set_value(f32::from(level.percent()), window, cx);
        });
        self.set_brightness(level, cx);
        cx.stop_propagation();
    }

    /// Returns whether anything on screen moves: an effect tab, or a ready device whose effect
    /// moves while a stage shows it.
    fn animating(&self, cx: &Context<'_, Self>) -> bool {
        match self.tabs.active() {
            Doc::Effect(_) => true,
            Doc::Layout | Doc::Lights(_) => self.model.read(cx).devices().iter().any(|device| {
                device.status() == Status::Ready
                    && device
                        .lighting()
                        .is_some_and(|lighting| lighting.effect.animates())
            }),
            Doc::Settings => false,
        }
    }

    /// Renders every device's effect at the current time, and asks for the next frame while
    /// anything moves and the window can be seen: every frame, or after [`REDUCED_FRAME`] when
    /// motion is reduced. Nothing moving means no frames at all.
    fn tick(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        let now = cx.background_executor().now();
        let at = now.saturating_duration_since(self.epoch);
        self.clock = at;
        self.model.update(cx, |list, _| {
            list.devices_mut()
                .for_each(|device| sample_effects::render(device, at));
        });
        if !self.animating(cx) || !window.is_visible() {
            self.pace = (None, None);
            return;
        }
        let gap = self.pace.0.map(|last| now.saturating_duration_since(last));
        self.pace = (Some(now), model::smoothed_fps(self.pace.1, gap));
        match self.motion {
            Motion::Full => window.request_animation_frame(),
            Motion::Reduced if self.frame.is_none() => {
                let timer = cx.background_executor().timer(REDUCED_FRAME);
                self.frame = Some(cx.spawn(async move |this, app| {
                    timer.await;
                    this.update(app, |lights, entity_cx| {
                        lights.frame = None;
                        entity_cx.notify();
                    })
                    .unwrap_or_default();
                }));
            }
            Motion::Reduced => {}
        }
    }
}

impl Render for Lights {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.tick(window, cx);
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

    /// Checks that slider values round down to whole percents and stay in range.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn slider_values_become_whole_percents() {
        assert_eq!(percent(42.9).percent(), 42);
        assert_eq!(percent(-3.).percent(), 0);
        assert_eq!(percent(250.).percent(), 100);
        assert_eq!(percent(0.).percent(), 0);
    }

    /// Checks that devices start stacked down the canvas, one spacing apart.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn devices_start_stacked() {
        let list = sample::devices().unwrap();
        let positions = default_positions(&list);
        let first = positions[&DeviceId(1)];
        let third = positions[&DeviceId(3)];
        assert_eq!(first.x, third.x);
        assert_eq!(third.y - first.y, crate::pages::layout::SPACING * 2.);
    }
}
