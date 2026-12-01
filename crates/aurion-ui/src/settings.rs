//! The settings window, its own window beside the main one.
//!
//! A search field and the categories sit at the left and, at the right, each
//! setting is a row of its title, a muted line on what it does and its control.
//!
//! The rows are one table ([`Setting`]), each in one [`Category`]. The window is a view over the
//! app's own state: every control runs the same command the main window's would, so the
//! preferences keep one writer and the save state shown is the saver's own.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::TitleBar;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, ClickEvent, Context, Div, ElementId,
    Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, WindowBounds,
    WindowControlArea, WindowId, WindowOptions, div, px, size,
};
use strum::VariantArray as _;

use crate::about;
use crate::actions::MAX_QUERY;
use crate::app::{Choice, Lights, Motion};
use crate::fade::Surface;
use crate::icons::icon;
use crate::kit::ink::{Ground, icon_ink_on};
use crate::kit::input::frame_input;
use crate::kit::row::{Response, list_row, row_content, row_name};
use crate::kit::section::divider;
use crate::kit::select::SelectState;
use crate::kit::select::{MIXED, Wiring, select};
use crate::kit::swatch::chips;
use crate::kit::switch::switch;
use crate::live;
use crate::material::{self, Material, SeeThrough, Transparency};
use crate::palette::{SYSTEM, pal};
use crate::prefs::Saving;
use crate::selection::Selection;
use crate::service::{self, Link};
use crate::theme::{self, Face};
use crate::titlebar::{Caption, window_button};

/// The window's size when it opens, where the display's work area has room for it: as large
/// as Zed's settings window, on the owner's word over the boards' 760 x 480.
const OPEN: (f32, f32) = (1000., 680.);
/// The smallest the window may be made: the boards' first size.
const LEAST: (f32, f32) = (760., 480.);
/// The width of the column holding the search field and the categories, as the main
/// window's sidebar.
const SIDE: f32 = theme::SIDEBAR;
/// The widest a setting's title and line run: a readable measure.
const TEXT_MEASURE: f32 = 440.;
/// The least a setting's title and line keep when a long value, such as the preferences
/// file, takes the room beside them.
const TEXT_LEAST: f32 = 200.;
/// The room between a setting's text and its control.
const COLUMN_GAP: Pixels = theme::SPACE_24;
/// The room above and below a setting's text and control, inside its row.
const ROW_PAD: Pixels = theme::SPACE_16;
/// The room between a group's title and its first row.
const TITLE_GAP: Pixels = theme::SPACE_32;
/// What the transparency row says in place of its control while the material is opaque.
const SOLID_WORDS: &str = "None while the material is opaque";
/// The widest a setting's control runs.
const CONTROL_WIDTH: f32 = 200.;
/// The width of the block of rows in the card: the text's measure, the gap and a control.
const ROWS_WIDTH: f32 = 664.;

/// A group of settings, a row of the window's category list; [`Category::VARIANTS`] lists
/// them in the list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::VariantArray)]
pub(crate) enum Category {
    /// The theme.
    Appearance,
    /// The LED animation and the preferences file.
    General,
    /// The version and what the app is built with.
    About,
}

impl Category {
    /// Returns the category's name.
    pub(crate) const fn name(self) -> &'static str {
        self.facts().0
    }

    /// Returns the category's name and icon.
    const fn facts(self) -> (&'static str, IconName) {
        match self {
            Self::Appearance => ("Appearance", IconName::Palette),
            Self::General => ("General", IconName::SlidersHorizontal),
            Self::About => ("About", IconName::Info),
        }
    }
}

/// One setting or fact of the window; [`Setting::VARIANTS`] lists them in the window's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::VariantArray)]
pub(crate) enum Setting {
    /// The theme select.
    Theme,
    /// What shows behind the windows.
    Material,
    /// How much of it shows through.
    Transparency,
    /// Reduced LED animation.
    ReduceMotion,
    /// Where the preferences are kept, and whether the last write took.
    Preferences,
    /// The version.
    Version,
    /// The toolkit the window is drawn with.
    Interface,
    /// The typefaces.
    Fonts,
    /// The icons.
    Icons,
    /// Where the devices shown come from.
    Devices,
}

impl Setting {
    /// Returns the setting's category, title and the line on what it does.
    pub(crate) const fn facts(self) -> (Category, &'static str, &'static str) {
        match self {
            Self::Theme => (Category::Appearance, "Theme", "System follows Windows."),
            Self::Material => (
                Category::Appearance,
                "Window material",
                "What shows behind the window.",
            ),
            Self::Transparency => (
                Category::Appearance,
                "Transparency",
                "How much shows through.",
            ),
            Self::ReduceMotion => (
                Category::General,
                "Reduce LED animation",
                "Draws the LED previews at 30 frames a second instead of 60, for less load.",
            ),
            Self::Preferences => (
                Category::General,
                "Preferences file",
                "Keeps the theme, the sidebar and the page shown between runs.",
            ),
            Self::Version => (Category::About, "Version", "This build of Aurion."),
            Self::Interface => (
                Category::About,
                "Interface",
                "The toolkit the window is drawn with.",
            ),
            Self::Fonts => (Category::About, "Fonts", "The typefaces and their licence."),
            Self::Icons => (
                Category::About,
                "Icons",
                "Where the icons come from and their licence.",
            ),
            Self::Devices => (
                Category::About,
                "Devices",
                "Where the devices shown come from.",
            ),
        }
    }

    /// Returns whether the setting's title or line holds `query`, ignoring case.
    fn matches(self, query: &str) -> bool {
        let (_, title, line) = self.facts();
        [title, line]
            .iter()
            .any(|text| text.to_lowercase().contains(query))
    }
}

/// Returns the settings shown, in groups by category.
///
/// Those are the settings of `category` while `query` is blank, else every setting whose title
/// or line holds the query, ignoring case and only its first [`MAX_QUERY`] characters, in each
/// category that has one.
pub(crate) fn shown(category: Category, query: &str) -> Vec<(Category, Vec<Setting>)> {
    let query: String = query
        .trim()
        .chars()
        .take(MAX_QUERY)
        .flat_map(char::to_lowercase)
        .collect();
    Category::VARIANTS
        .iter()
        .filter(|each| !query.is_empty() || **each == category)
        .map(|each| {
            let settings = Setting::VARIANTS
                .iter()
                .copied()
                .filter(|setting| setting.facts().0 == *each && setting.matches(&query))
                .collect::<Vec<_>>();
            (*each, settings)
        })
        .filter(|(_, settings)| !settings.is_empty())
        .collect()
}

/// What a change seen only in one window redraws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Redraw {
    /// Every view of the app, the main window's kept drawing included.
    App,
    /// Only the window the change was seen in.
    Window,
}

/// The settings window's state, held by the app.
pub(crate) struct SettingsState {
    /// The window while it is open.
    window: Option<AnyWindowHandle>,
    /// The category shown while the search is blank.
    pub(crate) category: Category,
    /// The search field, while the window is open.
    query: Option<Entity<InputState>>,
    /// Whether the search field is to be emptied before the window is next drawn.
    clear: Clear,
}

/// Whether the search field is to be emptied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clear {
    /// It keeps what is typed.
    Kept,
    /// It is emptied before the window is next drawn, so the category chosen shows.
    Due,
}

impl SettingsState {
    /// Returns the settings window while it is open.
    pub(crate) const fn window(&self) -> Option<AnyWindowHandle> {
        self.window
    }

    /// Returns what a hover in window `id` redraws: only that window when it is the settings
    /// window, which is drawn afresh each time, else the app, so the main window's kept
    /// drawing is rebuilt.
    pub(crate) fn redraw(&self, id: WindowId) -> Redraw {
        match self.window {
            Some(open) if open.window_id() == id => Redraw::Window,
            Some(_) | None => Redraw::App,
        }
    }

    /// Shows `category`, emptying the search, so the category shows whatever was typed.
    pub(crate) fn turn_to(&mut self, category: Category) {
        self.category = category;
        self.clear = Clear::Due;
    }

    /// Returns the search the window shows while `typed` is in its field: none while the
    /// field is about to be emptied.
    fn query_shown<'a>(&self, typed: &'a str) -> &'a str {
        match self.clear {
            Clear::Kept => typed,
            Clear::Due => "",
        }
    }

    /// Forgets the window and its search field, once the window is closed.
    fn forget(&mut self) {
        self.window = None;
        self.query = None;
    }
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            window: None,
            category: Category::Appearance,
            query: None,
            clear: Clear::Kept,
        }
    }
}

/// The settings window's root view: it draws the app's settings and follows its changes.
struct SettingsView {
    /// The app.
    lights: Entity<Lights>,
    /// The app's and the search field's subscriptions, held for the window's life.
    _subscriptions: [Subscription; 2],
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let body = self
            .lights
            .update(cx, |lights, cx| body(lights, window, cx));
        div()
            .size_full()
            .font_family(cx.theme().font_family.clone())
            .text_color(pal(cx).text)
            .child(body)
    }
}

impl Lights {
    /// Opens the settings window, or brings it to the front when it is open; once this update
    /// ends, since the new window draws the app at once.
    pub(crate) fn open_settings(&self, cx: &mut Context<'_, Self>) {
        let lights = cx.entity();
        let open = self.settings.window;
        App::defer(cx, move |cx| show(&lights, open, cx));
    }

    /// Closes the settings window, when it is open.
    pub(crate) fn close_settings(&mut self, cx: &mut App) {
        if let Some(open) = self.settings.window {
            open.update(cx, |_, window, _| window.remove_window())
                .unwrap_or_default();
        }
        self.settings.forget();
    }
}

/// Brings the settings window `open` to the front, or opens it when it is gone, and tells
/// `lights` about the window it opened.
fn show(lights: &Entity<Lights>, open: Option<AnyWindowHandle>, cx: &mut App) {
    if let Some(open) = open
        && open
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let work = cx.primary_display().map(|display| {
        let area = display.visible_bounds().size;
        (f32::from(area.width), f32::from(area.height))
    });
    let (width, height) = opening_size(work);
    let (least_width, least_height) = LEAST;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width), px(height)),
            cx,
        ))),
        window_min_size: Some(size(px(least_width), px(least_height))),
        window_background: lights.read(cx).material.appearance(),
        app_id: Some("aurion".to_owned()),
        ..TitleBar::window_options()
    };
    let mut field = None;
    let watched = lights.clone();
    let closing = lights.downgrade();
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        material::round_window(window, pal(cx));
        window.on_window_should_close(cx, move |_, cx| {
            closing
                .update(cx, |app, cx| {
                    app.settings.forget();
                    cx.notify();
                })
                .unwrap_or_default();
            true
        });
        let query = cx.new(|cx| InputState::new(window, cx));
        field = Some(query.clone());
        cx.new(|cx| SettingsView {
            _subscriptions: [
                cx.observe(&watched, |_, _, cx| cx.notify()),
                cx.subscribe(&query, |_, _, _: &InputEvent, cx| cx.notify()),
            ],
            lights: watched,
        })
    });
    match opened {
        Ok((handle, _)) => lights.update(cx, |lights, cx| {
            lights.settings.window = Some(handle);
            lights.settings.query = field;
            cx.notify();
        }),
        Err(error) => crate::report(&error),
    }
}

/// Returns the window's titlebar: its name in the drag area, and the window buttons.
fn titlebar(glass: Ground, cx: &App) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .h(theme::TITLEBAR)
        .child(
            Face::Strong
                .apply(div().id("settings-drag"), cx)
                .window_control_area(WindowControlArea::Drag)
                .flex()
                .flex_1()
                .items_center()
                .h_full()
                .pl(theme::SPACE_16)
                .child("Settings"),
        )
        .child(window_button(Caption::Minimise, glass, cx))
        .child(window_button(Caption::Close, glass, cx))
}

/// Whether the search field holds a query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Search {
    /// It is blank: the chosen category shows.
    Blank,
    /// It holds a query: the settings matching it show, from every category.
    Typed,
}

/// Returns the window's opening size in a display work area `work` wide and tall: [`OPEN`]
/// where it fits, else the work area, never under [`LEAST`].
fn opening_size(work: Option<(f32, f32)>) -> (f32, f32) {
    let (width, height) = OPEN;
    let (least_width, least_height) = LEAST;
    work.map_or(OPEN, |(room_width, room_height)| {
        (
            width.min(room_width).max(least_width),
            height.min(room_height).max(least_height),
        )
    })
}

/// Returns the column of the search field and the categories, the one shown chosen while
/// the search is blank.
fn side(screen: &Lights, search: Search, window: &Window, cx: &Context<'_, Lights>) -> Div {
    let field = screen.settings.query.as_ref().map(|query| {
        frame_input(
            (query, "Search settings"),
            (px(SIDE) - theme::SPACE_8 * 2., screen.frame_alpha()),
            window,
            cx,
        )
    });
    let rows = Category::VARIANTS.iter().copied().map(|category| {
        let key = ElementId::Name(format!("settings-{}", category.name()).into());
        let chosen = match search {
            Search::Typed => Selection::Unselected,
            Search::Blank => Selection::of(&category, &screen.settings.category),
        };
        let content = |level| {
            row_content()
                .gap(theme::SPACE_12)
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(icon_ink_on(level, Ground::Glass(screen.frame_alpha()), cx))
                        .child(icon(category.facts().1, theme::ICON)),
                )
                .child(row_name(category.name(), level, cx))
        };
        list_row((&key, 0, Response::Fade), chosen, content, screen, cx).on_click(cx.listener(
            move |this, _: &ClickEvent, _, cx| {
                this.settings.turn_to(category);
                cx.notify();
            },
        ))
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(px(SIDE))
        .child(div().px(theme::SPACE_8).pb(theme::SPACE_8).children(field))
        .children(rows)
}

/// Returns the control or value of `setting` at the right of its row.
fn control(setting: Setting, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let value = |text: SharedString| {
        Face::Small
            .apply(div(), cx)
            .text_color(pal(cx).text)
            .max_w(px(CONTROL_WIDTH * 1.5))
            .truncate()
            .child(text)
            .into_any_element()
    };
    match setting {
        Setting::Theme => theme_select(screen, cx),
        Setting::Material => look_select(
            "material",
            Material::VARIANTS
                .iter()
                .map(|&each| (each.name().into(), each))
                .collect(),
            (screen.material, &screen.selects.material),
            Wiring {
                state: |this| &mut this.selects.material,
                pick: Lights::choose_material,
                trails: None,
                none: MIXED,
            },
            (screen, cx),
        ),
        Setting::Transparency => match screen.material.see_through() {
            SeeThrough::Solid => value(SOLID_WORDS.into()),
            SeeThrough::Shows => look_select(
                "transparency",
                Transparency::VARIANTS
                    .iter()
                    .map(|&each| (each.name().into(), each))
                    .collect(),
                (screen.transparency, &screen.selects.transparency),
                Wiring {
                    state: |this| &mut this.selects.transparency,
                    pick: Lights::choose_transparency,
                    trails: None,
                    none: MIXED,
                },
                (screen, cx),
            ),
        },
        Setting::ReduceMotion => switch(
            "reduce-motion",
            "Reduce LED animation",
            Selection::of(&screen.motion, &Motion::Reduced),
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_motion(cx)))
        .into_any_element(),
        Setting::Preferences => {
            let (file, state) = preferences_lines(screen.saver.shown(), screen.saver.saving());
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(Face::Data.apply(div(), cx).min_w_0().truncate().child(file))
                .children(state.map(|state| {
                    Face::Small
                        .apply(div(), cx)
                        .text_color(pal(cx).text_3)
                        .child(state)
                }))
                .into_any_element()
        }
        Setting::Version
        | Setting::Interface
        | Setting::Fonts
        | Setting::Icons
        | Setting::Devices => value(
            fact(setting, screen.service.link())
                .unwrap_or_default()
                .into(),
        ),
    }
}

/// Returns the value of an About fact while the devices come as `link` says, or `None` for a
/// setting with a control.
pub(crate) const fn fact(setting: Setting, link: &Link) -> Option<&'static str> {
    match setting {
        Setting::Version => Some(env!("CARGO_PKG_VERSION")),
        Setting::Interface => Some("GPUI through gpui-kit 0.11.0"),
        Setting::Fonts => Some("IBM Plex Sans and Mono, OFL 1.1"),
        Setting::Icons => Some("Lucide, ISC"),
        Setting::Devices => Some(service::source(link)),
        Setting::Theme
        | Setting::Material
        | Setting::Transparency
        | Setting::ReduceMotion
        | Setting::Preferences => None,
    }
}

/// Returns the preferences row's lines: the file as `shown` names it, and under it whether
/// the last write took, as `saving` says; with no config folder, one line says so.
fn preferences_lines(shown: Option<&str>, saving: Saving<'_>) -> (String, Option<String>) {
    let state = match saving {
        Saving::Off => None,
        Saving::NotWritten => Some("Not written yet".to_owned()),
        Saving::Saved => Some("Saved".to_owned()),
        Saving::Failed(cause) => Some(format!("Not saved: {cause}")),
    };
    match (shown, state) {
        (Some(file), state) => (file.to_owned(), state),
        (None, _) => ("Not kept: no config folder".to_owned(), None),
    }
}

/// Returns the preview chips of theme `choice`; System's are those of the theme the system's
/// setting gives now.
fn preview(choice: Choice, screen: &Lights, cx: &App) -> AnyElement {
    chips(&screen.palette_of(choice, cx.window_appearance()), cx).into_any_element()
}

/// Returns a select `id` of the window look over `options`, `chosen` shown, as wide as every
/// setting's control.
fn look_select<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: Vec<(SharedString, T)>,
    (chosen, state): (T, &SelectState),
    wiring: Wiring<T>,
    (screen, cx): (&Lights, &Context<'_, Lights>),
) -> AnyElement {
    div()
        .w(px(CONTROL_WIDTH))
        .child(select(
            id,
            (options, Some(chosen)),
            (state, wiring),
            screen,
            cx,
        ))
        .into_any_element()
}

/// Returns the theme select: System, then every theme on offer, each with its chips.
fn theme_select(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let options: Vec<(SharedString, Choice)> = std::iter::once((SYSTEM.into(), Choice::System))
        .chain(
            screen
                .themes
                .iter()
                .map(|(id, theme)| (theme.name.clone(), Choice::Theme(id))),
        )
        .collect();
    let wiring = Wiring {
        state: |this| &mut this.selects.theme,
        pick: Lights::choose_theme,
        trails: Some((preview, preview)),
        none: MIXED,
    };
    div()
        .w(px(CONTROL_WIDTH))
        .child(select(
            "theme",
            (options, Some(screen.choice)),
            (&screen.selects.theme, wiring),
            screen,
            cx,
        ))
        .into_any_element()
}

/// Returns one setting's row, the one row every settings page draws.
///
/// Its title over its line sit in a column up to [`TEXT_MEASURE`] wide, its control centred on the row against the right
/// edge, [`ROW_PAD`] above and below; a row whose text wraps grows.
fn row(setting: Setting, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let (_, title, line) = setting.facts();
    div()
        .flex()
        .items_center()
        .gap(COLUMN_GAP)
        .py(ROW_PAD)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(TEXT_LEAST))
                .max_w(px(TEXT_MEASURE))
                .child(Face::Ui.apply(div(), cx).child(title))
                .child(Face::Small.apply(div(), cx).child(line)),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .ml_auto()
                .min_w_0()
                .child(control(setting, screen, cx)),
        )
}

/// Returns `settings`' rows with the quiet divider between each two.
fn rows(settings: Vec<Setting>, screen: &Lights, cx: &Context<'_, Lights>) -> Vec<Div> {
    let mut drawn = Vec::with_capacity(settings.len().saturating_mul(2));
    for (index, setting) in settings.into_iter().enumerate() {
        if index > 0 {
            drawn.push(divider(cx));
        }
        drawn.push(row(setting, screen, cx));
    }
    drawn
}

/// What the settings window shows at its right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shows {
    /// The About page: the banner, the mark and name, and the facts.
    About,
    /// The rows of the settings shown.
    Rows,
}

/// Returns what the window shows with `category` chosen and `query` in the search: the
/// About page while About is chosen and nothing is searched for, else rows.
fn page_of(category: Category, query: &str) -> Shows {
    match (category, query.trim().is_empty()) {
        (Category::About, true) => Shows::About,
        (Category::About, false) | (Category::Appearance | Category::General, _) => Shows::Rows,
    }
}

/// Returns the card of the settings shown: each group's name as a title, then its rows; or a
/// line saying nothing matches.
fn settings_column(screen: &Lights, query: &str, cx: &Context<'_, Lights>) -> impl IntoElement {
    let card = div()
        .flex_1()
        .min_w_0()
        .mr(theme::INSET)
        .mb(theme::INSET)
        .rounded(theme::RADIUS_CARD)
        .overflow_hidden()
        .bg(pal(cx).center);
    let column = div().id("settings-rows").size_full().overflow_y_scroll();
    if page_of(screen.settings.category, query) == Shows::About {
        return card.child(column.child(about::page(screen, cx)));
    }
    let groups = shown(screen.settings.category, query);
    let none = groups.is_empty().then(|| {
        Face::Small
            .apply(div(), cx)
            .text_color(pal(cx).text_3)
            .child("No setting matches the search.")
    });
    let block = div()
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(ROWS_WIDTH))
        .children(none)
        .children(groups.into_iter().map(|(category, settings)| {
            div()
                .flex()
                .flex_col()
                .pb(theme::SPACE_24)
                .child(
                    Face::Display
                        .apply(div(), cx)
                        .pb(TITLE_GAP - ROW_PAD)
                        .child(category.name()),
                )
                .children(rows(settings, screen, cx))
        }));
    card.child(column.child(div().p(theme::SPACE_32).child(block)))
}

/// Returns the window's whole body, built over the app's state in `window`.
fn body(screen: &mut Lights, window: &mut Window, cx: &mut Context<'_, Lights>) -> AnyElement {
    let drawing = screen.fades.draw_on(Surface::Settings);
    screen.clock = cx
        .background_executor()
        .now()
        .saturating_duration_since(screen.epoch);
    let typed = screen
        .settings
        .query
        .as_ref()
        .map(|query| query.read(cx).value())
        .unwrap_or_default();
    let query = screen.settings.query_shown(&typed).to_owned();
    if screen.settings.clear == Clear::Due {
        if let Some(field) = screen.settings.query.clone() {
            field.update(cx, |field, cx| field.set_value("", window, cx));
        }
        screen.settings.clear = Clear::Kept;
    }
    let search = if query.trim().is_empty() {
        Search::Blank
    } else {
        Search::Typed
    };
    let element = div()
        .flex()
        .flex_col()
        .size_full()
        .bg(material::at(pal(cx).window, screen.frame_alpha()))
        .child(titlebar(Ground::Glass(screen.frame_alpha()), cx))
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(side(screen, search, window, cx))
                .child(settings_column(screen, &query, cx)),
        )
        .into_any_element();
    screen.keep_prefs(cx);
    if screen.fades.take_moving(drawing) {
        live::ask_frame(&screen.live, crate::pace::FULL, window);
    }
    element
}

#[cfg(test)]
mod tests {
    use gpui_kit::WindowHandle;

    use super::*;

    /// Returns the groups [`shown`] gives, as category and setting names.
    fn names(category: Category, query: &str) -> Vec<(&'static str, Vec<&'static str>)> {
        shown(category, query)
            .into_iter()
            .map(|(category, settings)| {
                let titles = settings.iter().map(|setting| setting.facts().1).collect();
                (category.name(), titles)
            })
            .collect()
    }

    /// Checks the rows' measures, written out.
    ///
    /// A 440 px text column, a 24 px gap and a 200 px control make the 664 px block, which fits the card of the opening window inside 32 px;
    /// a two-line row is its title, its line and 16 px above and below; and a group's title
    /// sits 32 px over its first row's text.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_rows_keep_their_measure() {
        let gap = f32::from(COLUMN_GAP);
        assert!((TEXT_MEASURE + gap + CONTROL_WIDTH - ROWS_WIDTH).abs() < f32::EPSILON);
        assert_eq!((TEXT_MEASURE, gap, CONTROL_WIDTH), (440., 24., 200.));
        let (width, _) = OPEN;
        let card = width - SIDE - f32::from(theme::INSET);
        assert_eq!(card, 752.);
        assert!(ROWS_WIDTH <= 2_f32.mul_add(-f32::from(theme::SPACE_32), card));
        let two_lines = Face::Ui.line() + Face::Small.line() + ROW_PAD * 2.;
        assert_eq!(two_lines, px(72.));
        assert_eq!(TITLE_GAP - ROW_PAD + ROW_PAD, px(32.));
    }

    /// Checks the window's opening size: 1000 x 680 where the work area has room, the work
    /// area where it has less, and never under 760 x 480.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_window_opens_large_within_the_work_area() {
        assert_eq!(opening_size(None), (1000., 680.));
        assert_eq!(opening_size(Some((1920., 1040.))), (1000., 680.));
        assert_eq!(opening_size(Some((900., 600.))), (900., 600.));
        assert_eq!(opening_size(Some((640., 400.))), (760., 480.));
        assert!((SIDE - 240.).abs() < f32::EPSILON);
    }

    /// Checks the rows shown with a blank search: the category's own, in order.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_blank_search_shows_the_category() {
        assert_eq!(
            names(Category::General, "  "),
            [("General", vec!["Reduce LED animation", "Preferences file"])]
        );
        assert_eq!(
            names(Category::Appearance, ""),
            [(
                "Appearance",
                vec!["Theme", "Window material", "Transparency"]
            )]
        );
    }

    /// Checks the search: titles and lines in any case, across categories, nothing for no
    /// match, and only the first 64 characters of a long query looked at.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_search_matches_titles_and_lines() {
        assert_eq!(
            names(Category::Appearance, "LICENCE"),
            [("About", vec!["Fonts", "Icons"])]
        );
        assert_eq!(
            names(Category::About, "windows"),
            [("Appearance", vec!["Theme"])]
        );
        assert_eq!(
            names(Category::About, "frames"),
            [("General", vec!["Reduce LED animation"])]
        );
        let none: Vec<(&str, Vec<&str>)> = Vec::new();
        assert_eq!(names(Category::About, "bluetooth"), none);
        assert_eq!(names(Category::About, &"a".repeat(10_000)), none);
        let capped = "Draws the LED previews at 30 frames a second instead of 60, for lzzz";
        assert_eq!(
            names(Category::About, capped),
            [("General", vec!["Reduce LED animation"])]
        );
    }

    /// Checks that closing the window forgets it and its search field.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_closed_window_is_forgotten() {
        let mut state = SettingsState {
            window: Some(WindowHandle::<SettingsView>::new(WindowId::from(7)).into()),
            category: Category::About,
            query: None,
            clear: Clear::Kept,
        };
        state.forget();
        assert!(state.window.is_none());
        assert!(state.query.is_none());
    }

    /// Checks that turning to a category, as About does, shows it whatever was typed in the
    /// search.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn about_shows_about_whatever_was_typed() {
        let mut state = SettingsState::default();
        assert_eq!(state.query_shown("licence"), "licence");
        state.turn_to(Category::About);
        let typed = state.query_shown("licence");
        assert_eq!(
            names(state.category, typed),
            [(
                "About",
                vec!["Version", "Interface", "Fonts", "Icons", "Devices"]
            )]
        );
    }

    /// Checks what the right side shows: the About page only for About with a blank search.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn about_has_its_own_page() {
        assert_eq!(page_of(Category::About, " "), Shows::About);
        assert_eq!(page_of(Category::About, "font"), Shows::Rows);
        assert_eq!(page_of(Category::General, ""), Shows::Rows);
        let devices = |link: &Link| fact(Setting::Devices, link);
        assert_eq!(devices(&Link::Samples), Some("Samples"));
        assert_eq!(
            devices(&Link::Connecting),
            Some("The lighting service, connecting")
        );
        assert_eq!(devices(&Link::Connected), Some("The lighting service"));
        assert_eq!(
            devices(&Link::Failed("gone".to_owned())),
            Some("The lighting service, not reachable")
        );
        assert_eq!(fact(Setting::Theme, &Link::Samples), None);
    }

    /// Checks what a hover redraws: only the settings window when it is in it, else the app.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_settings_hover_redraws_only_its_window() {
        let state = SettingsState {
            window: Some(WindowHandle::<SettingsView>::new(WindowId::from(7)).into()),
            category: Category::Appearance,
            query: None,
            clear: Clear::Kept,
        };
        assert_eq!(state.redraw(WindowId::from(7)), Redraw::Window);
        assert_eq!(state.redraw(WindowId::from(1)), Redraw::App);
        assert_eq!(
            SettingsState::default().redraw(WindowId::from(7)),
            Redraw::App
        );
    }

    /// Checks the preferences row: the file and one word for each outcome, the cause kept;
    /// with no config folder, one line alone.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_save_state_is_said_truthfully() {
        let line = |saving| preferences_lines(Some("%APPDATA%/Aurion/preferences.toml"), saving);
        let file = "%APPDATA%/Aurion/preferences.toml".to_owned();
        assert_eq!(
            preferences_lines(None, Saving::Off),
            ("Not kept: no config folder".to_owned(), None)
        );
        assert_eq!(
            line(Saving::NotWritten),
            (file.clone(), Some("Not written yet".to_owned()))
        );
        assert_eq!(
            line(Saving::Saved),
            (file.clone(), Some("Saved".to_owned()))
        );
        assert_eq!(
            line(Saving::Failed("disk full")),
            (file, Some("Not saved: disk full".to_owned()))
        );
    }
}
