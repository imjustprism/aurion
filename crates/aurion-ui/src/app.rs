//! The app's root view and its state.
//!
//! The window: the titlebar, the sidebar with the navigation and the devices list, the centre
//! showing one page under its header, and the right "Lighting" inspector.
//! This view owns the page shown and the list's selection, the docks, the state of the lighting controls
//! and the layout drag, and shares the in-memory model with the live layer of [`crate::live`],
//! which paints the LEDs. It is drawn as a cached view: it rebuilds only when its state changes.

use std::cell::Cell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aurion_core::{ParamId, Rgb8, RoomPoint};
use aurion_proto::{
    Change, Command, CommandError, Device, DeviceId, DeviceList, ProtoError, Status,
};
use gpui_kit::base::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, Styled as _, Subscription, Window,
    WindowAppearance, div, px,
};

use crate::actions::{Action, Lit};
use crate::chooser::{self, Chooser};
use crate::colour;
use crate::fade::{DOCK_FADE, Fades, Surface, Transitions};
use crate::finder::Finder;
use crate::kit::gallery;
use crate::kit::input::Entry;
use crate::kit::menu::{Anchor, Dismissed};
use crate::kit::select::{Look, SelectState};
use crate::lighting::{colour_params, level, percent, step_params, swatch_step};
use crate::live::{self, Board};
use crate::material::{self, Material, Transparency};
use crate::model::{self, Accent, Pick, Shared};
use crate::nav::Nav;
use crate::pages::layout::{self, units};
use crate::palette::{self, Palette, ThemeId, Themes, pal};
use crate::panel::Panel;
use crate::prefs::{Prefs, Saver, WindowPlace};
use crate::profiles::Shelf;
use crate::settings::SettingsState;
use crate::setup::SetupForm;
use crate::workspace::{Direction, Doc, Row, kept_on, page_of, rows, step};
use crate::{centre, finder, left, lists, sample, theme, titlebar};
use strum::{IntoStaticStr, VariantArray};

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

/// Whether the page header shows the frame rate, which `--fps` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fps {
    /// Not shown: the default.
    Hidden,
    /// Shown, small, while something moves.
    Shown,
}

/// What the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    /// The workspace.
    Workspace,
    /// Every kit component in every state, for review.
    Kit,
}

/// What the app starts with besides its devices.
#[derive(Debug)]
pub(crate) struct Boot {
    /// The themes on offer.
    pub(crate) themes: Themes,
    /// What the window shows.
    pub(crate) page: Page,
    /// The preferences read at start.
    pub(crate) prefs: Prefs,
    /// The config folder the preferences are kept in; `None` keeps nothing.
    pub(crate) config: Option<PathBuf>,
    /// The profiles read at start.
    pub(crate) shelf: Shelf,
    /// Whether the page header shows the frame rate.
    pub(crate) fps: Fps,
    /// Whether the interface's transitions run, as the system's reduced-motion setting said.
    pub(crate) transitions: Transitions,
}

/// Where the Lighting dock's changes go while a device is selected; [`VariantArray::VARIANTS`]
/// lists them in the order the "Apply to" select does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray)]
pub(crate) enum ApplyTo {
    /// The selected device.
    ThisDevice,
    /// Every device that is ready to light.
    AllDevices,
}

impl ApplyTo {
    /// Returns the choice's words in the "Apply to" select.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::ThisDevice => "This device",
            Self::AllDevices => "All devices",
        }
    }
}

/// The selects' states.
pub(crate) struct Selects {
    /// The theme choice in Settings.
    pub(crate) theme: SelectState,
    /// The window material choice in Settings.
    pub(crate) material: SelectState,
    /// The transparency choice in Settings.
    pub(crate) transparency: SelectState,
    /// The Lighting dock's "Apply to" target.
    pub(crate) apply: SelectState,
    /// The effect choice in the Lighting dock, and on the kit page.
    pub(crate) effect: SelectState,
    /// The profile chooser in the titlebar.
    pub(crate) profile: SelectState,
    /// The direction choice in the Lighting dock.
    pub(crate) direction: SelectState,
}

impl Selects {
    /// Returns every select closed, each with its own focus stop.
    fn new(cx: &Context<'_, Lights>) -> Self {
        let state = || SelectState::new(cx.focus_handle().tab_stop(true));
        Self {
            theme: state(),
            material: state(),
            transparency: state(),
            apply: state(),
            effect: state(),
            profile: state().look(Look::Row(gpui_kit::assets::IconName::Layers)),
            direction: state(),
        }
    }
}

/// A side of the window with a dock; [`VariantArray::VARIANTS`] lists them left first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray)]
pub(crate) enum Side {
    /// The left dock.
    Left,
    /// The right dock.
    Right,
}

/// Whether a dock shows; its `&'static str` is the word the preference file writes for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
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

/// The tab of the right dock; its `&'static str` is the word the preference file writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum RightTab {
    /// The effect, colour and brightness controls.
    Lighting,
    /// The selected device's facts.
    Details,
}

impl RightTab {
    /// Returns the tab's name in the dock's header, which shows them in
    /// [`VariantArray::VARIANTS`] order.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Lighting => "Lighting",
            Self::Details => "Details",
        }
    }
}

/// How often the LED previews repaint; its `&'static str` is the word the preference file
/// writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Motion {
    /// At most 60 frames a second.
    Full,
    /// At most 30 frames a second.
    Reduced,
}

/// The theme the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Follow the system's light or dark setting.
    System,
    /// One theme of [`Lights::themes`].
    Theme(ThemeId),
}

/// Whether a press began on a control and the button is still down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    /// No press began on it.
    Idle,
    /// The button went down on it and is still down.
    Held,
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
    /// The main colour's preset swatches, in [`theme::led_presets`] order.
    pub(crate) swatches: [FocusHandle; 9],
    /// Every other colour parameter's swatches, each row in [`theme::led_presets`] order.
    pub(crate) colour_rows: Vec<(ParamId, [FocusHandle; 9])>,
    /// The layout canvas: the arrows nudge the device picked on it.
    pub(crate) canvas: FocusHandle,
}

/// The slider of one step parameter.
pub(crate) struct StepSlider {
    /// The parameter it sets.
    pub(crate) id: ParamId,
    /// Its state.
    pub(crate) state: Entity<SliderState>,
    /// Its focus handle.
    pub(crate) focus: FocusHandle,
}

/// The app's state.
pub(crate) struct Lights {
    /// The devices, shared with the live layer.
    pub(crate) model: Entity<DeviceList>,
    /// The slots the live layer paints, laid out afresh each time this view is drawn.
    pub(crate) live: Board,
    /// The page the centre shows.
    pub(crate) doc: Doc,
    /// Whether the page header shows the frame rate.
    pub(crate) fps: Fps,
    /// The selected row of the devices tree; the right dock acts on it.
    pub(crate) row: Row,
    /// The devices whose zones show in the tree.
    pub(crate) expanded: HashSet<DeviceId>,
    /// The left dock, and its fade between its rail and its width.
    pub(crate) left: Panel,
    /// The right dock, and its fade between hidden and its width.
    pub(crate) right: Panel,
    /// The right dock's tab.
    pub(crate) right_tab: RightTab,
    /// The dock divider being dragged.
    resizing: Option<Side>,
    /// The accent of this frame: the selected lights' colour, worked out each render.
    pub(crate) accent: Rgb8,
    /// The themes on offer: the built-ins, then the user's.
    pub(crate) themes: Themes,
    /// The theme chosen; held in memory only until the service stores settings.
    pub(crate) choice: Choice,
    /// The focus handles of the controls that take keys.
    pub(crate) focus: Focus,
    /// The brightness slider's state.
    pub(crate) brightness: Entity<SliderState>,
    /// A slider for every step parameter, in [`ParamId`] order.
    pub(crate) steps: Vec<StepSlider>,
    /// The hex colour input's state.
    pub(crate) hex: Entity<InputState>,
    /// Whether the hex input's last entry was taken.
    pub(crate) hex_entry: Entry,
    /// The LED count form, while it is shown.
    pub(crate) setup: Option<SetupForm>,
    /// The device being dragged on the layout canvas.
    drag: Option<Drag>,
    /// The device last picked on the layout canvas: drawn above the others, outlined, and
    /// moved by the arrows.
    pub(crate) top: Option<DeviceId>,
    /// How often the previews repaint.
    pub(crate) motion: Motion,
    /// What shows behind the windows.
    pub(crate) material: Material,
    /// How much of it shows through.
    pub(crate) transparency: Transparency,
    /// The main window, whose background the window look sets.
    pub(crate) main: AnyWindowHandle,
    /// When the fades' clock started, read from GPUI's own clock.
    pub(crate) epoch: Instant,
    /// The time this view was last rendered, since [`Lights::epoch`].
    pub(crate) clock: Duration,
    /// The hover, focus and selection colour fades of the controls.
    pub(crate) fades: Fades,
    /// What the window shows.
    pub(crate) page: Page,
    /// Where the Lighting dock's changes go while a device is selected.
    pub(crate) apply_to: ApplyTo,
    /// The selects' states.
    pub(crate) selects: Selects,
    /// The last command the model refused, said in the page header until one is taken or the
    /// page changes.
    pub(crate) refusal: Option<CommandError>,
    /// Writes the preferences once they stop changing.
    pub(crate) saver: Saver,
    /// The profiles on offer and the one shown.
    pub(crate) shelf: Shelf,
    /// The profile chooser's popovers and its last refusal.
    pub(crate) chooser: Chooser,
    /// The app menu while it is open, and where.
    pub(crate) app_menu: Option<Anchor>,
    /// The menu the press that last closed one closed, and where it went down, so the same
    /// press on that menu's button does not open it again.
    pub(crate) dismissed: Option<Dismissed>,
    /// The settings window's state.
    pub(crate) settings: SettingsState,
    /// Where the main window was when last drawn, which the preferences keep.
    pub(crate) place: Option<WindowPlace>,
    /// The command palette while it is open.
    pub(crate) finder: Option<Finder>,
    /// The device whose menu is open, and where.
    pub(crate) menu: Option<(DeviceId, Point<Pixels>)>,
    /// Whether the left button went down on the colour ring and is still held.
    pub(crate) ring: Press,
    /// Where the stage is scrolled to, while its drawing is larger than it.
    pub(crate) stage_scroll: ScrollHandle,
    /// Where the stage's LED count form was laid out, while it is shown; a click there stays
    /// with the form.
    pub(crate) form_area: Rc<Cell<Option<Bounds<Pixels>>>>,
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

/// Returns the value a slider event carries, for a change or a release; `None` for a range.
const fn slid(event: &SliderEvent) -> Option<f32> {
    match event {
        SliderEvent::Change(SliderValue::Single(value))
        | SliderEvent::Release(SliderValue::Single(value)) => Some(*value),
        SliderEvent::Change(SliderValue::Range(..))
        | SliderEvent::Release(SliderValue::Range(..)) => None,
    }
}

/// Returns the subscriptions the app holds for its life: the brightness and step sliders, the
/// hex input, and the window's visibility, bounds and appearance.
fn subscriptions(
    brightness: &Entity<SliderState>,
    steps: &[StepSlider],
    hex: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<'_, Lights>,
) -> Vec<Subscription> {
    let mut held = vec![
        cx.subscribe_in(brightness, window, |this, _, event: &SliderEvent, _, cx| {
            if let Some(value) = slid(event) {
                this.set_brightness(percent(value), cx);
            }
        }),
        cx.subscribe_in(hex, window, |this, _, event: &InputEvent, win, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_hex(win, cx);
            }
        }),
        cx.observe_window_visibility(window, |_, _, _, cx| cx.notify()),
        cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
        cx.observe_window_appearance(window, |this, win, cx| this.apply_theme(win, cx)),
    ];
    for step in steps {
        let id = step.id;
        held.push(cx.subscribe_in(
            &step.state,
            window,
            move |this, _, event: &SliderEvent, _, cx| {
                if let Some(value) = slid(event).and_then(|value| level(id, value)) {
                    this.set_param(value, cx);
                }
            },
        ));
    }
    held
}

/// Writes the preferences due when the window closes, and closes the settings window with it.
fn flush_on_close(window: &Window, cx: &Context<'_, Lights>) {
    let lights = cx.weak_entity();
    window.on_window_should_close(cx, move |window, cx| {
        lights
            .update(cx, |lights, cx| {
                lights.place_window(window);
                lights.flush_prefs();
                lights.close_settings(cx);
            })
            .unwrap_or_default();
        true
    });
}

impl Lights {
    /// Returns the app over `model`, laying out its live colours on `live`, as `boot` says, with
    /// the preferences it was given shown and the tree focused.
    pub(crate) fn new(
        (model, live): (Entity<DeviceList>, Board),
        boot: Boot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let brightness = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.));
        let handle = |app: &mut Context<'_, Self>| app.focus_handle().tab_stop(true);
        let steps: Vec<StepSlider> = step_params()
            .map(|(id, min, max)| StepSlider {
                id,
                state: cx.new(|_| {
                    let range = (f32::from(min), f32::from(max));
                    SliderState::new().min(range.0).max(range.1).step(1.)
                }),
                focus: handle(cx),
            })
            .collect();
        let hex = cx.new(|cx| InputState::new(window, cx).placeholder("#RRGGBB"));
        let subscriptions = subscriptions(&brightness, &steps, &hex, window, cx);
        let focus = Focus {
            tree: handle(cx),
            brightness: handle(cx),
            swatches: theme::led_presets().map(|_| handle(cx)),
            colour_rows: colour_params()
                .filter(|id| *id != ParamId::Colour)
                .map(|id| (id, theme::led_presets().map(|_| handle(cx))))
                .collect(),
            canvas: handle(cx),
        };
        window.focus(&focus.tree, cx);
        flush_on_close(window, cx);
        let defaults = Prefs::default();
        let mut screen = Self {
            expanded: expanded_at_start(model.read(cx)),
            model,
            live,
            doc: Doc::Lights,
            fps: boot.fps,
            row: Row::All,
            left: Panel::settled(defaults.left, boot.transitions.length(DOCK_FADE)),
            right: Panel::settled(defaults.right, boot.transitions.length(DOCK_FADE)),
            right_tab: defaults.right_tab,
            resizing: None,
            accent: colour::from_rgba(palette::DARK.accent),
            themes: boot.themes,
            choice: Choice::Theme(ThemeId::DEFAULT),
            focus,
            brightness,
            steps,
            hex,
            hex_entry: Entry::Fine,
            setup: None,
            drag: None,
            top: None,
            motion: defaults.motion,
            material: defaults.material,
            transparency: defaults.transparency,
            main: window.window_handle(),
            epoch: cx.background_executor().now(),
            clock: Duration::ZERO,
            fades: Fades::new(boot.transitions),
            page: boot.page,
            apply_to: ApplyTo::ThisDevice,
            selects: Selects::new(cx),
            menu: None,
            ring: Press::Idle,
            stage_scroll: ScrollHandle::new(),
            form_area: Rc::default(),
            refusal: None,
            saver: Saver::new(boot.config.as_deref()),
            shelf: boot.shelf,
            chooser: Chooser::default(),
            app_menu: None,
            dismissed: None,
            settings: SettingsState::default(),
            place: None,
            finder: None,
            _subscriptions: subscriptions,
        };
        screen.restore(&boot.prefs, window, cx);
        screen.apply_theme(window, cx);
        screen
    }

    /// Returns the palette the choice gives in `window`: the chosen theme's, or for the
    /// system choice "Dark" or "Light" as the window's appearance says.
    fn chosen_palette(&self, window: &Window) -> Palette {
        self.palette_of(self.choice, window.appearance())
    }

    /// Returns the palette `choice` gives while the system's appearance is `appearance`.
    pub(crate) fn palette_of(&self, choice: Choice, appearance: WindowAppearance) -> Palette {
        match choice {
            Choice::System => match appearance {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => palette::DARK,
                WindowAppearance::Light | WindowAppearance::VibrantLight => palette::LIGHT,
            },
            Choice::Theme(id) => self
                .themes
                .get(id)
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

    /// Returns what the strips' buttons show as on.
    pub(crate) fn lit(&self) -> Lit {
        let open = |open: bool| if open { Shown::Open } else { Shown::Closed };
        Lit {
            nav: self.nav(),
            left: self.left.shown(),
            right: self.right.shown(),
            finder: open(self.finder.is_some()),
            profile_menu: open(self.chooser.menu.is_some()),
            settings: self.settings.shown(),
            motion: self.motion,
        }
    }

    /// Returns the navigation entry the page shown belongs to, which its row highlights and
    /// whose list the left dock shows.
    pub(crate) const fn nav(&self) -> Nav {
        self.doc.nav()
    }

    /// Goes to navigation entry `nav`: shows its page (the selected lights, the effects or the
    /// layout), opening the left dock from its rail for the devices and effects lists.
    pub(crate) fn go_to(&mut self, nav: Nav, cx: &mut Context<'_, Self>) {
        let list = match nav {
            Nav::Devices | Nav::Effects => Shown::Open,
            Nav::Layout => self.left.shown(),
        };
        if self.left.shown() != list {
            self.toggle_dock(Side::Left, cx);
        }
        self.open_doc(page_of(nav), cx);
    }

    /// Shows page `doc` in the centre.
    pub(crate) fn open_doc(&mut self, doc: Doc, cx: &mut Context<'_, Self>) {
        self.show_page(doc);
        cx.notify();
    }

    /// Makes `doc` the page shown; a refusal said on another page is forgotten, so it never
    /// stands over a page it is not about.
    fn show_page(&mut self, doc: Doc) {
        self.refusal = kept_on(self.doc, doc, self.refusal.take());
        self.chooser.failed = kept_on(self.doc, doc, self.chooser.failed.take());
        self.doc = doc;
    }

    /// Selects tree row `row`, shows its lights' stage, and its lighting in the right dock;
    /// a device that needs setup opens the LED count form.
    pub(crate) fn select(&mut self, row: Row, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.row = row;
        self.apply_to = ApplyTo::ThisDevice;
        let pick = row.pick();
        self.show_page(Doc::Lights);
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

    /// Returns how long a dock takes to open or close: [`DOCK_FADE`], or nothing under
    /// reduced motion.
    pub(crate) const fn dock_length(&self) -> Duration {
        self.fades.transitions().length(DOCK_FADE)
    }

    /// Shows or hides the dock on `side`, fading it over its length; the left dock
    /// closes to its rail.
    fn show_dock(&mut self, side: Side, shown: Shown, cx: &mut Context<'_, Self>) {
        let now = cx.background_executor().now();
        let clock = now.saturating_duration_since(self.epoch);
        let panel = match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        };
        panel.show(shown, clock);
        cx.notify();
    }

    /// Opens or closes the dock on `side`.
    pub(crate) fn toggle_dock(&mut self, side: Side, cx: &mut Context<'_, Self>) {
        let shown = match side {
            Side::Left => {
                self.chooser.fold();
                self.left.shown()
            }
            Side::Right => self.right.shown(),
        };
        self.show_dock(side, shown.toggled(), cx);
    }

    /// Shows `tab` in the right dock, opening the dock.
    pub(crate) fn show_right_tab(&mut self, tab: RightTab, cx: &mut Context<'_, Self>) {
        self.right_tab = tab;
        self.show_dock(Side::Right, Shown::Open, cx);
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
                let width = x - f32::from(theme::FRAME + theme::HAIRLINE);
                self.left.set_width(px(width.clamp(least, most).round()));
                cx.notify();
            }
            Some(Side::Right) => {
                let (_, least, most) = theme::RIGHT_DOCK;
                let width = f32::from(window.viewport_size().width - theme::FRAME) - x;
                self.right.set_width(px(width.clamp(least, most).round()));
                cx.notify();
            }
            None => {
                let space = self.model.read(cx).space();
                let scale = layout::fit(centre::body(self, window), space).scale;
                self.move_drag(event.position, scale, cx);
            }
        }
    }

    /// Ends a divider or layout drag.
    fn on_release(&mut self, cx: &mut Context<'_, Self>) {
        self.ring = Press::Idle;
        if self.resizing.take().is_some() || self.drag.take().is_some() {
            cx.notify();
        }
    }

    /// Applies `command` to the model, the one way any view changes it, and repaints; returns
    /// what it changed.
    ///
    /// # Errors
    ///
    /// The model's [`CommandError`] when it refuses the command, which then changes nothing.
    pub(crate) fn apply(
        &self,
        command: &Command,
        cx: &mut Context<'_, Self>,
    ) -> Result<Vec<Change>, CommandError> {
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
        self.show_page(Doc::Lights);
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
            Ok(_) => {
                self.setup = None;
                self.sync_controls(window, cx);
            }
            Err(error) => {
                if let Some(open) = self.setup.as_mut() {
                    open.refuse(error);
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

    /// Handles the keys no control took: an action's shortcut from [`Action::of_keystroke`]
    /// runs it, and Tab and Shift+Tab move the focus to the next or previous control.
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let keystroke = &event.keystroke;
        if let Some(action) = Action::of_keystroke(keystroke) {
            action.run(self, window, cx);
        } else if keystroke.key == "tab" && !keystroke.modifiers.control {
            if keystroke.modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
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

    /// Handles the swatches' keys: the arrows move focus over the presets of the main colour
    /// and, under them, those of each other colour the effect takes, as [`swatch_step`] says.
    pub(crate) fn on_swatch_key(
        &self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Shared::Same(effect) = self.shown(cx).effect else {
            return;
        };
        let others = self
            .focus
            .colour_rows
            .iter()
            .filter(|(id, _)| effect.uses(*id))
            .map(|(_, handles)| handles);
        let grid: Vec<&[FocusHandle; 9]> = std::iter::once(&self.focus.swatches)
            .chain(others)
            .collect();
        let Some(at) = grid.iter().enumerate().find_map(|(row, handles)| {
            let index = handles
                .iter()
                .position(|handle| handle.is_focused(window))?;
            Some((row, index))
        }) else {
            return;
        };
        let rows = grid.len();
        let count = self.focus.swatches.len();
        let Some((row, index)) = swatch_step(at, &event.keystroke.key, (rows, count)) else {
            return;
        };
        if let Some(handle) = grid.get(row).and_then(|handles| handles.get(index)) {
            window.focus(handle, cx);
        }
        cx.stop_propagation();
    }
}

impl Render for Lights {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        live::clear(&self.live);
        let drawing = self.fades.draw_on(Surface::Main);
        self.form_area.set(None);
        self.clock = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.epoch);
        let palette = *pal(cx);
        self.accent = match model::accent(self.model.read(cx), self.pick()) {
            Accent::Lit(colour) => {
                palette::readable(colour, colour::from_rgba(palette.center), palette.base)
            }
            Accent::Many => colour::from_rgba(palette.text),
            Accent::Unlit => colour::from_rgba(palette.accent),
        };
        let root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(material::at(pal(cx).window, self.alphas().frame))
            .font_family(cx.theme().font_family.clone())
            .text_color(pal(cx).text)
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, win, cx| this.on_key(event, win, cx)),
            )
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
                    .mx(theme::FRAME)
                    .mb(theme::FRAME)
                    .rounded(theme::FRAME)
                    .border(theme::HAIRLINE)
                    .border_color(pal(cx).border)
                    .bg(material::at(pal(cx).panel, self.alphas().container))
                    .children(left::dock(self, cx))
                    .child(centre::content(self, window, cx)),
                Page::Kit => gallery::page(self, window, cx),
            })
            .children(lists::device_menu(self, cx))
            .children(chooser::popovers(self, window, cx))
            .children(finder::finder(self, window, cx));
        let moving = [self.left, self.right]
            .iter()
            .any(|panel| panel.moving(self.clock));
        if self.fades.take_moving(drawing) || moving {
            live::ask_frame(&self.live, crate::pace::FULL, window);
        }
        self.place_window(window);
        self.keep_prefs(cx);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the right dock's tabs and the "Apply to" choices: every one listed, in order,
    /// with its words.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn dock_choices_are_listed_in_order() {
        let tabs: Vec<&str> = RightTab::VARIANTS.iter().map(|tab| tab.name()).collect();
        assert_eq!(tabs, ["Lighting", "Details"]);
        let targets: Vec<&str> = ApplyTo::VARIANTS.iter().map(|to| to.name()).collect();
        assert_eq!(targets, ["This device", "All devices"]);
    }

    /// Checks what a slider event carries: a single value, never a range.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn slider_events_carry_one_value() {
        assert_eq!(
            slid(&SliderEvent::Change(SliderValue::Single(4.5))),
            Some(4.5)
        );
        assert_eq!(
            slid(&SliderEvent::Release(SliderValue::Range(1., 2.))),
            None
        );
    }
}
