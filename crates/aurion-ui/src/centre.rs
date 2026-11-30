//! The centre of the workspace: the tab bar with back and forward, the breadcrumb row with its
//! toggles, and the active tab's body.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};

use crate::app::{Lights, Motion, RightTab, Shown};
use crate::icons::icon;
use crate::kit::icon_button::icon_button;
use crate::kit::ink::{icon_ink, label_ink, lit};
use crate::kit::tooltip::Tip;
use crate::lists::kind_icon;
use crate::model::{self, Pick};
use crate::nav::Nav;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::{Direction, Doc, Row};
use crate::{left, pages};

/// The narrowest a tab shrinks to when the bar is full.
const TAB_MIN: f32 = 96.;

/// Returns a tab's title and icon.
fn label(doc: Doc, cx: &App, screen: &Lights) -> (String, IconName) {
    match doc {
        Doc::Lights(Pick::All) => ("All lights".to_owned(), Nav::Devices.icon()),
        Doc::Lights(Pick::Device(id)) => screen.model.read(cx).get(id).map_or_else(
            || ("Device".to_owned(), Nav::Devices.icon()),
            |device| (model::friendly_name(device), kind_icon(device.kind)),
        ),
        Doc::Effects => (Nav::Effects.name().to_owned(), Nav::Effects.icon()),
        Doc::Effect(effect) => (effect.name().to_owned(), Nav::Effects.icon()),
        Doc::Layout => (Nav::Layout.name().to_owned(), Nav::Layout.icon()),
        Doc::Settings => (Nav::Settings.name().to_owned(), Nav::Settings.icon()),
    }
}

/// Returns the close button of tab `index`, in tab group `group`: always shown on the active
/// tab, on the others only while the pointer is over the tab.
fn close_button(
    screen: &Lights,
    (index, active, group): (usize, bool, SharedString),
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let key = ElementId::NamedInteger("tab-close".into(), u64::try_from(index).unwrap_or(0));
    let (close, level) = lit(
        div().id(key.clone()),
        &key,
        Selection::Unselected,
        screen,
        cx,
    );
    close
        .flex()
        .items_center()
        .justify_center()
        .size(theme::ICON)
        .rounded(theme::RADIUS)
        .text_color(icon_ink(level, cx))
        .when(!active, |close| {
            close
                .opacity(0.)
                .group_hover(group, |style| style.opacity(1.))
        })
        .hover(|style| style.bg(pal(cx).selected))
        .tooltip(Tip::new("Close tab").build())
        .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
            cx.stop_propagation();
            this.close_doc(index, win, cx);
        }))
        .child(icon(IconName::Close, theme::SMALL_ICON))
}

/// Returns tab `index` showing `doc`: active on the centre's fill in bright text, others on
/// the panel fill in dim text; a close button shows on hover for every tab but `All lights`.
fn tab(screen: &Lights, index: usize, doc: Doc, cx: &Context<'_, Lights>) -> impl IntoElement {
    let active = screen.tabs.active() == doc;
    let (title, glyph) = label(doc, cx, screen);
    let group: SharedString = format!("tab-{index}").into();
    let close = doc
        .closable()
        .then(|| close_button(screen, (index, active, group.clone()), cx));
    let key = ElementId::NamedInteger("tab".into(), u64::try_from(index).unwrap_or(0));
    let (tab, level) = lit(
        div().id(key.clone()),
        &key,
        Selection::of(&doc, &screen.tabs.active()),
        screen,
        cx,
    );
    Face::Ui
        .apply(tab, cx)
        .group(group)
        .relative()
        .flex()
        .min_w(px(TAB_MIN))
        .items_center()
        .gap(theme::SPACE_6)
        .h_full()
        .pl(theme::SPACE_12)
        .pr(theme::SPACE_8)
        .border_r(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .cursor_pointer()
        .map(|tab| {
            if active {
                tab.bg(pal(cx).center)
            } else {
                tab.border_b(theme::HAIRLINE)
            }
        })
        .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| match doc {
            Doc::Lights(pick) => {
                let row = match pick {
                    Pick::All => Row::All,
                    Pick::Device(id) => Row::Device(id),
                };
                this.select(row, win, cx);
            }
            Doc::Effects | Doc::Effect(_) | Doc::Layout | Doc::Settings => this.open_doc(doc, cx),
        }))
        .child(
            div()
                .text_color(icon_ink(level, cx))
                .child(icon(glyph, theme::ICON)),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(label_ink(level, cx))
                .child(title),
        )
        .child(div().w(theme::ICON).children(close))
}

/// Returns the tab bar: back and forward, then the open tabs, left-aligned.
fn tab_bar(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let walk = |id: &'static str, glyph: IconName, name: &'static str, direction: Direction| {
        icon_button(
            id,
            (glyph, theme::ICON, Tip::new(name)),
            Selection::Unselected,
            screen,
            cx,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
            this.walk_history(direction, win, cx);
        }))
    };
    let tabs = screen
        .tabs
        .docs()
        .iter()
        .enumerate()
        .map(|(index, doc)| tab(screen, index, *doc, cx));
    div()
        .flex()
        .flex_shrink_0()
        .h(theme::TAB_BAR)
        .overflow_hidden()
        .bg(pal(cx).panel)
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .px(theme::SPACE_4)
                .border_b(theme::HAIRLINE)
                .border_r(theme::HAIRLINE)
                .border_color(pal(cx).border)
                .child(walk("back", IconName::ArrowLeft, "Go back", Direction::Up))
                .child(walk(
                    "forward",
                    IconName::ArrowRight,
                    "Go forward",
                    Direction::Down,
                )),
        )
        .children(tabs)
        .child(
            div()
                .flex_1()
                .h_full()
                .border_b(theme::HAIRLINE)
                .border_color(pal(cx).border),
        )
}

/// Returns the breadcrumb of the active tab, such as `Lian Li fan hub › Port 2`.
fn breadcrumb(screen: &Lights, cx: &App) -> String {
    let doc = screen.tabs.active();
    let (title, _) = label(doc, cx, screen);
    let zone = match (doc, screen.row) {
        (Doc::Lights(Pick::Device(id)), Row::Zone(of, index)) if id == of => screen
            .model
            .read(cx)
            .get(id)
            .and_then(|device| device.zones().get(index))
            .map(|zone| zone.name().to_owned()),
        _ => None,
    };
    match (doc, zone) {
        (_, Some(zone)) => format!("{title} \u{203a} {zone}"),
        (Doc::Effect(_), None) => format!("Effects \u{203a} {title}"),
        (Doc::Lights(_) | Doc::Effects | Doc::Layout | Doc::Settings, None) => title,
    }
}

/// Returns the breadcrumb row: the path at the left, the details and animation toggles at the
/// right.
fn toolbar(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let details = Selection::of(
        &(screen.right.shown, screen.right_tab),
        &(Shown::Open, RightTab::Details),
    );
    let reduced = Selection::of(&screen.motion, &Motion::Reduced);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::SPACE_2)
        .h(theme::TOOLBAR)
        .pl(theme::SPACE_12)
        .pr(theme::SPACE_4)
        .bg(pal(cx).center)
        .border_b(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .child(
            Face::Small
                .apply(div(), cx)
                .flex_1()
                .min_w_0()
                .truncate()
                .child(breadcrumb(screen, cx)),
        )
        .child(
            icon_button(
                "details",
                (IconName::Info, theme::ICON, Tip::new("Show details")),
                details,
                screen,
                cx,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.show_right_tab(RightTab::Details, cx);
            })),
        )
        .child(
            icon_button(
                "motion",
                (
                    IconName::Pause,
                    theme::ICON,
                    Tip::new("Reduce LED animation"),
                ),
                reduced,
                screen,
                cx,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_motion(cx))),
        )
}

/// Returns the size of the active tab's body in `window`: the window less the docks and their
/// edges, the titlebar, the tab bar, the breadcrumb row and the status bar.
pub(crate) fn body(screen: &Lights, window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    let right = match screen.right.shown {
        Shown::Open => f32::from(screen.right.width) + 1.,
        Shown::Closed => 0.,
    };
    let left = f32::from(left::width(screen)) + 1.;
    let chrome = theme::TITLEBAR + theme::TAB_BAR + theme::TOOLBAR + theme::STATUS_BAR;
    (
        f32::from(viewport.width) - left - right,
        f32::from(viewport.height - chrome),
    )
}

/// Returns the centre: tab bar, breadcrumb row and the active tab's body.
pub(crate) fn centre(
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let body: AnyElement = match screen.tabs.active() {
        Doc::Lights(pick) => pages::stage::stage(screen, pick, window, cx),
        Doc::Effects => pages::effects::list(screen, cx),
        Doc::Effect(effect) => pages::effects::doc(screen, effect, cx),
        Doc::Layout => pages::layout::doc(screen, window, cx),
        Doc::Settings => pages::settings::doc(screen, cx),
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(tab_bar(screen, cx))
        .child(toolbar(screen, cx))
        .child(
            div()
                .id("centre-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        )
}
