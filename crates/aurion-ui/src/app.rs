//! The app's root view and its state.
//!
//! The window: the titlebar, the sidebar on the window's frame, and beside it the content card
//! showing one page. This view owns the page shown and the sidebar's selection, the sidebar's
//! fold, the state of the lighting controls and the layout drag, and shares the in-memory
//! model with the live layer of [`crate::live`], which paints the LEDs. It is drawn as a cached
//! view: it rebuilds only when its state changes.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use aurion_core::{ParamId, RoomPoint};
use aurion_proto::{
    Change, Command, CommandError, Device, DeviceId, DeviceList, ProtoError, Status, Target,
};
use gpui_kit::base::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Pixels, Point, Render, Styled as _, Subscription, Window, WindowAppearance, div,
};

use crate::actions::Action;
use crate::chooser::{self, Chooser};
use crate::fade::{Fades, SIDEBAR_FADE, Surface, Transitions};
use crate::finder::Finder;
use crate::kit::gallery;
use crate::kit::input::Entry;
use crate::kit::menu::{Anchor, Dismissed};
use crate::kit::select::SelectState;
use crate::lighting::{colour_params, level, percent, step_params, swatch_step};
use crate::live::{self, Board};
use crate::material::{self, Material, Transparency};
use crate::model::{Pick, Shared};
use crate::nav::Nav;
use crate::pages::layout::{self, units};
use crate::palette::{self, Palette, ThemeId, Themes, pal};
use crate::panel::Panel;
use crate::prefs::{Prefs, Saver, WindowPlace};
use crate::profiles::Shelf;
use crate::service::{self, Service};
use crate::settings::SettingsState;
use crate::setup::SetupForm;
use crate::workspace::{Direction, Doc, Row, kept_on, page_of, rows, step};
use crate::{centre, finder, left, lists, sample, theme, titlebar};
use strum::{IntoStaticStr, VariantArray};

/// What the app starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    /// The lighting service's devices: the default.
    Service,
    /// The sample devices, with no service, which `--samples` asks for.
    Samples,
    /// No devices, until the user looks again; for reviewing the empty state.
    Empty,
    /// The sample devices behind the component kit's review page.
    Kit,
}

/// Whether the card shows the frame rate at its top corner, which `--fps` asks for.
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
    /// Where the devices come from.
    pub(crate) start: Start,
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

/// The selects' states.
pub(crate) struct Selects {
    /// The theme choice in Settings.
    pub(crate) theme: SelectState,
    /// The window material choice in Settings.
    pub(crate) material: SelectState,
    /// The transparency choice in Settings.
    pub(crate) transparency: SelectState,
    /// Where the Effects page sets its effect.
    pub(crate) use_on: SelectState,
    /// The effect choice on the kit page.
    pub(crate) effect: SelectState,
    /// The direction choice among an effect's controls.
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
            use_on: state(),
            effect: state(),
            direction: state(),
        }
    }
}

/// Whether the sidebar shows; its `&'static str` is the word the preference file writes for
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Shown {
    /// It shows.
    Open,
    /// It is folded away.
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
    /// The selected row of the sidebar's lights; the lights page acts on it.
    pub(crate) row: Row,
    /// The devices whose units show under them in the sidebar.
    pub(crate) expanded: HashSet<DeviceId>,
    /// The sidebar, and its fade between folded away and open.
    pub(crate) sidebar: Panel,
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
    /// Where the devices come from: the service, or the samples.
    pub(crate) service: Service,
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
    /// The selects' states.
    pub(crate) selects: Selects,
    /// Where the Effects page's Apply sets its effect: every ready device or one.
    pub(crate) use_on: Target,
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
        Start::Service | Start::Empty => Ok(DeviceList::default()),
    }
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
            expanded: service::several_zones(model.read(cx)),
            model,
            live,
            doc: Doc::Lights,
            fps: boot.fps,
            row: Row::All,
            sidebar: Panel::settled(defaults.sidebar, boot.transitions.length(SIDEBAR_FADE)),
            themes: boot.themes,
            choice: Choice::Theme(ThemeId::DEFAULT),
            focus,
            brightness,
            steps,
            hex,
            hex_entry: Entry::Fine,
            setup: None,
            drag: None,
            service: Service::samples(),
            top: None,
            motion: defaults.motion,
            material: defaults.material,
            transparency: defaults.transparency,
            main: window.window_handle(),
            epoch: cx.background_executor().now(),
            clock: Duration::ZERO,
            fades: Fades::new(boot.transitions),
            page: boot.page,
            selects: Selects::new(cx),
            use_on: Target::AllDevices,
            menu: None,
            ring: Press::Idle,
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
        let palette = self.chosen_palette(window);
        theme::use_palette(&palette, cx);
        material::round_window(window, &palette);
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

    /// Returns the navigation entry the page shown belongs to, which its row highlights.
    pub(crate) const fn nav(&self) -> Nav {
        self.doc.nav()
    }

    /// Goes to navigation entry `nav`: shows its page.
    pub(crate) fn go_to(&mut self, nav: Nav, cx: &mut Context<'_, Self>) {
        self.open_doc(page_of(nav), cx);
    }

    /// Shows page `doc` in the card.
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

    /// Selects sidebar row `row` and shows its lights' page; a device that needs setup opens
    /// the LED count form.
    pub(crate) fn select(&mut self, row: Row, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.row = row;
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
                        Status::Ready | Status::Unsupported | Status::Faulted(_) => None,
                    })
            }
        };
        self.setup = pending.map(|id| SetupForm::new(self, id, window, cx));
        self.sync_controls(window, cx);
        cx.notify();
    }

    /// Toggles whether device `id`'s units show under it in the sidebar.
    pub(crate) fn toggle(&mut self, id: DeviceId, cx: &mut Context<'_, Self>) {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
        }
        cx.notify();
    }

    /// Returns how long the sidebar takes to open or close: [`SIDEBAR_FADE`], or nothing under
    /// reduced motion.
    pub(crate) const fn dock_length(&self) -> Duration {
        self.fades.transitions().length(SIDEBAR_FADE)
    }

    /// Folds the sidebar away or opens it, fading over its length.
    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<'_, Self>) {
        let now = cx.background_executor().now();
        let clock = now.saturating_duration_since(self.epoch);
        self.chooser.fold();
        self.sidebar.show(self.sidebar.shown().toggled(), clock);
        cx.notify();
    }

    /// Follows the pointer while a layout device is dragged.
    fn on_move(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<'_, Self>) {
        if self.drag.is_none() {
            return;
        }
        let space = self.model.read(cx).space();
        let scale = layout::fit(centre::body(self, window), space).scale;
        self.move_drag(event.position, scale, cx);
    }

    /// Ends a layout drag and a press on the colour ring.
    fn on_release(&mut self, cx: &mut Context<'_, Self>) {
        self.ring = Press::Idle;
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    /// Applies `command` to the model, the one way any view changes it, sends it to the service
    /// when linked, and repaints; returns what it changed.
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
        if applied.is_ok() {
            self.service.send(command);
        }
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

    /// Handles the sidebar's keys: Up and Down move the selection, Right and Left show and
    /// hide a device's units, and Left on a unit goes to its device.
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
        self.clock = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.epoch);
        let root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(material::at(pal(cx).window, self.frame_alpha()))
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
                    .children(left::sidebar(self, cx))
                    .child(centre::card(self, window, cx)),
                Page::Kit => gallery::page(self, window, cx),
            })
            .children(lists::device_menu(self, cx))
            .children(chooser::popovers(self, window, cx))
            .children(finder::finder(self, window, cx));
        let moving = self.sidebar.moving(self.clock);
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
