//! The left dock's lists: the devices tree with its context menu, the effects, the devices'
//! layout positions and the setting groups.

use std::time::Duration;

use aurion_core::{EffectKind, EffectParams, Lighting, Rgb8, VariantArray as _};
use aurion_proto::{Device, Status, Topology};
use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, Div, ElementId, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Stateful, StatefulInteractiveElement as _, Styled as _, canvas, div, point,
    px,
};

use crate::app::Lights;
use crate::icons::icon;
use crate::kit::badge::{Badge, Dot, badge};
use crate::kit::ink::tint;
use crate::kit::menu::{Item, menu};
use crate::kit::row::{list_row, row_content, row_icon, row_name};
use crate::kit::section::section_header;
use crate::kit::swatch::colour_dot;
use crate::leds;
use crate::model::{self, Shared};
use crate::palette::pal;
use crate::render;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::{Doc, Row};

/// The LEDs on an effect row's strip, its dot and its pitch.
const STRIP: (usize, f32, f32) = (8, 5., 7.);
/// The moment of an effect the static strips in the list show.
const SNAPSHOT: Duration = Duration::from_millis(1200);
/// The colour the effect strips use when the selected lights share none.
pub(crate) const STRIP_COLOUR: Rgb8 = Rgb8::new(255, 122, 26);

/// Returns the icon of a kind of device.
pub(crate) const fn kind_icon(kind: aurion_proto::DeviceKind) -> IconName {
    match kind {
        aurion_proto::DeviceKind::FanHub => IconName::Fan,
        aurion_proto::DeviceKind::Motherboard => IconName::CircuitBoard,
        aurion_proto::DeviceKind::Graphics => IconName::Gpu,
    }
}

/// Returns a device's live colour: its first LED, the warning colour when it needs setup, or
/// grey when it is not supported.
pub(crate) fn device_colour(device: &Device, cx: &App) -> Hsla {
    match device.status() {
        Status::Ready => {
            let live = device
                .zones()
                .iter()
                .find_map(|zone| zone.leds().first().copied());
            tint(leds::displayed(live.unwrap_or(theme::LED_OFF)))
        }
        Status::NeedsSetup => pal(cx).warn.into(),
        Status::Unsupported => pal(cx).text_3.into(),
    }
}

/// Returns a ready device row's one badge: its effect. A device that is not ready says why
/// through its dot's colour here, and in a badge on the stage and in the Lighting dock.
fn device_badge(device: &Device, cx: &App) -> Option<Div> {
    device
        .lighting()
        .filter(|_| device.status() == Status::Ready)
        .map(|lighting| badge(Badge::Neutral, lighting.effect.name(), Dot::Hidden, cx))
}

/// Returns tree row `row` holding what `content` makes: selected when the tree has it,
/// selecting it when clicked, and opening the device menu on a right click.
fn tree_row(
    row: Row,
    content: impl FnOnce(f32) -> Div,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let (id, depth, device) = match row {
        Row::All => (ElementId::Name("tree-all".into()), 0, None),
        Row::Device(device) => (
            ElementId::NamedInteger("tree-device".into(), u64::from(device.get())),
            0,
            Some(device),
        ),
        Row::Zone(device, index) => {
            let key = u64::from(device.get()) * 64 + u64::try_from(index).unwrap_or(0);
            (ElementId::NamedInteger("tree-zone".into(), key), 1, None)
        }
    };
    list_row(
        (&id, depth),
        Selection::of(&row, &screen.row),
        content,
        screen,
        cx,
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| this.select(row, win, cx)))
    .on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
            if let Some(device) = device {
                this.menu = Some((device, event.position));
                cx.notify();
            }
        }),
    )
    .into_any_element()
}

/// Returns the tree row of `device`: chevron, icon, name, its one badge and its live colour.
fn device_row(device: &Device, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let id = device.id();
    let open = screen.expanded.contains(&id);
    let chevron = div()
        .id(ElementId::NamedInteger(
            "chevron".into(),
            u64::from(id.get()),
        ))
        .flex_shrink_0()
        .text_color(pal(cx).text_3)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.toggle(id, cx);
            }),
        )
        .child(icon(
            if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            },
            theme::SMALL_ICON,
        ));
    let content = |level| {
        row_content()
            .ml(-theme::SPACE_4)
            .child(chevron)
            .child(row_icon(kind_icon(device.kind), level, cx))
            .child(row_name(model::friendly_name(device), level, cx))
            .children(device_badge(device, cx))
            .child(colour_dot(device_colour(device, cx), theme::DOT))
    };
    tree_row(Row::Device(id), content, screen, cx)
}

/// Returns the tree row of zone `index` of `device`: its name, its header label, and its LED
/// count.
fn zone_row(
    device: &Device,
    index: usize,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Option<AnyElement> {
    let zone = device.zones().get(index)?;
    let count = zone
        .topology()
        .led_count()
        .map_or_else(|| "\u{2014}".to_owned(), |count| count.to_string());
    let label = zone.label().map(|label| {
        Face::Data
            .apply(div(), cx)
            .text_color(pal(cx).text_3)
            .child(label.to_owned())
    });
    let content = |level| {
        row_content()
            .pl(theme::SPACE_12 + theme::SPACE_2)
            .child(row_name(zone.name().to_owned(), level, cx).flex_none())
            .children(label)
            .child(div().flex_1())
            .child(badge(Badge::Count, count, Dot::Hidden, cx))
    };
    Some(tree_row(Row::Zone(device.id(), index), content, screen, cx))
}

/// Returns the devices tree under its header: `All lights`, then each device with its zones
/// when open.
pub(crate) fn tree(screen: &Lights, cx: &Context<'_, Lights>) -> Stateful<Div> {
    let list = screen.model.read(cx);
    let content = |level| {
        row_content()
            .pl(theme::SPACE_12 + theme::SPACE_2)
            .child(row_icon(IconName::LayoutGrid, level, cx))
            .child(row_name("All lights", level, cx))
    };
    let mut rows: Vec<AnyElement> = vec![tree_row(Row::All, content, screen, cx)];
    for device in list.devices() {
        rows.push(device_row(device, screen, cx));
        if screen.expanded.contains(&device.id()) {
            rows.extend(
                (0..device.zones().len()).filter_map(|index| zone_row(device, index, screen, cx)),
            );
        }
    }
    div()
        .id("tree")
        .track_focus(&screen.focus.tree)
        .on_key_down(
            cx.listener(|this, event: &KeyDownEvent, win, cx| this.on_tree_key(event, win, cx)),
        )
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .child(
            div()
                .px(theme::SPACE_12 + theme::SPACE_4)
                .child(section_header("Devices", None, cx)),
        )
        .children(rows)
}

/// Returns the device menu while one is open: open the device, set its LED counts when it
/// has strips, and copy its USB id when it has one.
pub(crate) fn device_menu(screen: &Lights, cx: &Context<'_, Lights>) -> Option<AnyElement> {
    let (id, at) = screen.menu?;
    let device = screen.model.read(cx).get(id)?;
    let mut items = vec![Item {
        icon: IconName::ArrowRight,
        label: "Open",
        run: Box::new(move |this, win, app| this.select(Row::Device(id), win, app)),
    }];
    let strips = device
        .zones()
        .iter()
        .any(|zone| matches!(zone.topology(), Topology::Strip(_)));
    if strips {
        items.push(Item {
            icon: IconName::Settings2,
            label: "Set LED counts",
            run: Box::new(move |this, win, app| this.open_setup(id, win, app)),
        });
    }
    if let Some(hardware) = device.hardware.as_ref() {
        let usb = format!("{}:{}", hardware.vendor, hardware.product);
        items.push(Item {
            icon: IconName::Copy,
            label: "Copy USB id",
            run: Box::new(move |_, _, app| {
                app.write_to_clipboard(ClipboardItem::new_string(usb.clone()));
            }),
        });
    }
    Some(menu(at, items, close_menu, screen, cx))
}

/// Closes the device menu.
fn close_menu(screen: &mut Lights) {
    screen.menu = None;
}

/// Returns `effect` with its own defaults in `colour`, for previews.
pub(crate) fn preview_lighting(effect: EffectKind, colour: Rgb8) -> Lighting {
    Lighting {
        params: EffectParams {
            colour,
            ..EffectParams::for_effect(effect)
        },
        ..Lighting::of(effect)
    }
}

/// Returns a strip of [`STRIP`] dots showing `effect` in `colour` at a fixed moment.
pub(crate) fn effect_strip(effect: EffectKind, colour: Rgb8) -> impl IntoElement {
    let lighting = preview_lighting(effect, colour);
    let (count, dot, pitch) = STRIP;
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let mut leds = [Rgb8::BLACK; STRIP.0];
            render::preview(&mut leds, &lighting, render::millis(SNAPSHOT), 0);
            for (index, led) in leds.iter().enumerate() {
                let x = f32::mul_add(pitch, leds::count_f32(index), dot / 2.);
                leds::paint_led(
                    point(bounds.origin.x + px(x), bounds.center().y),
                    dot,
                    Some(*led),
                    window,
                );
            }
        },
    )
    .flex_shrink_0()
    .w(px(f32::mul_add(pitch, leds::count_f32(count - 1), dot)))
    .h(px(dot))
}

/// Returns the position of `effect` in the effects' list, keying its row.
pub(crate) fn effect_index(effect: EffectKind) -> u64 {
    EffectKind::VARIANTS
        .iter()
        .position(|each| *each == effect)
        .and_then(|index| u64::try_from(index).ok())
        .unwrap_or(0)
}

/// Returns the effects list: one row per effect, opening its tab.
pub(crate) fn effects(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let colour = match screen.shown(cx).colour {
        Shared::Same(colour) => colour,
        Shared::None | Shared::Mixed => STRIP_COLOUR,
    };
    let active = screen.tabs.active();
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .children(EffectKind::VARIANTS.iter().map(|&effect| {
            let doc = Doc::Effect(effect);
            let content = |level| {
                row_content()
                    .child(row_icon(IconName::Sun, level, cx))
                    .child(row_name(effect.name(), level, cx))
                    .child(effect_strip(effect, colour))
            };
            let id = ElementId::NamedInteger("effect-row".into(), effect_index(effect));
            list_row((&id, 0), Selection::of(&doc, &active), content, screen, cx)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_doc(doc, cx)))
        }))
}

/// Returns the layout list: each device with its position on the canvas.
pub(crate) fn layout(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let list = screen.model.read(cx);
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .children(list.devices().iter().map(|device| {
            let at = screen
                .positions
                .get(&device.id())
                .copied()
                .unwrap_or_default();
            let place = format!("{:.0}, {:.0}", f32::from(at.x), f32::from(at.y));
            let content = |level| {
                row_content()
                    .child(row_icon(kind_icon(device.kind), level, cx))
                    .child(row_name(model::friendly_name(device), level, cx))
                    .child(
                        Face::Data
                            .apply(div(), cx)
                            .text_color(pal(cx).text_3)
                            .child(place),
                    )
            };
            let id = ElementId::NamedInteger("layout-row".into(), u64::from(device.id().get()));
            list_row((&id, 0), Selection::Unselected, content, screen, cx)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_doc(Doc::Layout, cx)))
        }))
}

/// Returns the settings list: one row per group.
pub(crate) fn settings(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .children(["Appearance", "General", "About"].map(|group| {
            let content = |level| {
                row_content()
                    .child(row_icon(IconName::Settings, level, cx))
                    .child(row_name(group, level, cx))
            };
            let id = ElementId::Name(group.into());
            list_row((&id, 0), Selection::Unselected, content, screen, cx).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.open_doc(Doc::Settings, cx)),
            )
        }))
}
