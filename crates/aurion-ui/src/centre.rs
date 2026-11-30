//! The centre of the workspace: the tab bar with back and forward, the breadcrumb row with its
//! toggles, and the active tab's body.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};

use std::path::Path;

use aurion_proto::DeviceList;

use crate::app::{Lights, Motion, RightTab, Shown};
use crate::icons::icon;
use crate::kit::icon_button::icon_button;
use crate::kit::ink::{icon_ink, label_ink, lit};
use crate::kit::tooltip::Tip;
use crate::model::{self, Pick, kind_icon};
use crate::nav::Nav;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::{Direction, Doc, Row};
use crate::{left, pages};

/// The narrowest a tab shrinks to when the bar is full.
const TAB_MIN: f32 = 96.;

/// Returns a tab's title and icon.
fn label(doc: Doc, list: &DeviceList) -> (String, IconName) {
    match doc {
        Doc::Lights(Pick::All) => ("All lights".to_owned(), Nav::Devices.icon()),
        Doc::Lights(Pick::Device(id)) => list.get(id).map_or_else(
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
    let (title, glyph) = label(doc, screen.model.read(cx));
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

/// Returns `count` LEDs in words, or that they are not set when unknown.
fn leds(count: Option<usize>) -> String {
    count.map_or_else(
        || "LEDs not set".to_owned(),
        |count| model::counted(count, "LED", "LEDs"),
    )
}

/// Returns what the breadcrumb row says about `doc` with tree row `row` selected: what its
/// tab does not, such as how many devices and LEDs it shows, a device's model, or where the
/// preferences are `saved`.
fn crumb(doc: Doc, row: Row, list: &DeviceList, saved: Option<&Path>) -> String {
    let devices = model::counted(list.devices().len(), "device", "devices");
    match doc {
        Doc::Lights(Pick::All) => {
            format!("{devices} \u{b7} {}", leds(Some(model::known_leds(list))))
        }
        Doc::Lights(Pick::Device(id)) => list.get(id).map_or_else(String::new, |device| {
            let zone = match row {
                Row::Zone(of, index) if of == id => device.zones().get(index),
                Row::All | Row::Device(_) | Row::Zone(..) => None,
            };
            match zone {
                Some(zone) => format!(
                    "{} \u{203a} {} \u{b7} {}",
                    device.name,
                    zone.name(),
                    leds(zone.topology().led_count())
                ),
                None => format!(
                    "{} \u{b7} {} \u{b7} {}",
                    device.name,
                    model::counted(device.zones().len(), "zone", "zones"),
                    leds(device.led_count())
                ),
            }
        }),
        Doc::Effects => {
            let target = match row.pick() {
                Pick::All => "All lights".to_owned(),
                Pick::Device(id) => list
                    .get(id)
                    .map_or_else(|| "the selected device".to_owned(), model::friendly_name),
            };
            format!("Click an effect to set it on {target}")
        }
        Doc::Effect(effect) => {
            let options: Vec<&str> = effect.params().iter().map(|spec| spec.label).collect();
            format!("Effects \u{203a} sets {}", options.join(", "))
        }
        Doc::Layout => format!("{devices} on the layout"),
        Doc::Settings => saved.map_or_else(
            || "Not saved: no config folder".to_owned(),
            |path| format!("Saved to {}", path.display()),
        ),
    }
}

/// Returns the breadcrumb row: what the tab does not say at the left, the details and animation toggles at the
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
                .child(crumb(
                    screen.tabs.active(),
                    screen.row,
                    screen.model.read(cx),
                    screen.saver.path(),
                )),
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

#[cfg(test)]
mod tests {
    use aurion_core::{EffectKind, VariantArray as _};
    use aurion_proto::DeviceId;

    use super::*;

    /// Checks the breadcrumb on the sample devices: it says counts and models, never the tab's
    /// own title, for every kind of tab.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_breadcrumb_never_repeats_the_tab() {
        let list = crate::sample::devices().unwrap();
        let hub = list.devices().first().unwrap().id();
        let saved = Path::new("C:/aurion/preferences.toml");
        let at = |doc, row| crumb(doc, row, &list, Some(saved));
        assert_eq!(
            at(Doc::Lights(Pick::All), Row::All),
            "3 devices \u{b7} 241 LEDs"
        );
        assert_eq!(
            at(Doc::Lights(Pick::Device(hub)), Row::Device(hub)),
            "UNI HUB SL-Infinity \u{b7} 4 zones \u{b7} 240 LEDs"
        );
        assert_eq!(
            at(Doc::Lights(Pick::Device(hub)), Row::Zone(hub, 1)),
            "UNI HUB SL-Infinity \u{203a} Port 2 \u{b7} 60 LEDs"
        );
        assert_eq!(
            at(Doc::Effects, Row::Device(hub)),
            "Click an effect to set it on Lian Li fan hub"
        );
        assert_eq!(
            at(Doc::Effect(EffectKind::Rainbow), Row::All),
            "Effects \u{203a} sets Speed, Direction, Spread"
        );
        assert_eq!(
            crumb(Doc::Settings, Row::All, &list, None),
            "Not saved: no config folder"
        );
        let mut docs = vec![
            Doc::Lights(Pick::All),
            Doc::Effects,
            Doc::Layout,
            Doc::Settings,
        ];
        docs.extend(
            list.devices()
                .iter()
                .map(|device| Doc::Lights(Pick::Device(device.id()))),
        );
        docs.extend(
            EffectKind::VARIANTS
                .iter()
                .map(|effect| Doc::Effect(*effect)),
        );
        for doc in docs {
            let (title, _) = label(doc, &list);
            assert!(!at(doc, Row::All).starts_with(&title), "{title}");
        }
        assert_eq!(
            at(Doc::Lights(Pick::Device(DeviceId::new(99))), Row::All),
            ""
        );
    }
}
