//! The stage: the selected lights drawn flat on a dark ground, in the layout the hardware has.
//!
//! A fan hub is one column of fans per port, a motherboard its strips as rows of dots, a
//! graphics card one bar. A device that needs setup shows its LED count form instead, and one
//! Aurion cannot drive says so.

use aurion_proto::{Device, DeviceKind, Status, Topology};
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, ElementId, InteractiveElement as _,
    IntoElement, ParentElement as _, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, canvas, div, point, px, size,
};

use crate::app::{Lights, Shown as DockShown};
use crate::kit::badge::{self, Dot, badge};
use crate::kit::button::{Height, Variant, button};
use crate::kit::empty::empty_state;
use crate::kit::ink::tint;
use crate::leds::{self, Shown};
use crate::model::{self, Pick};
use crate::palette::{StageFrame, pal};
use crate::setup;
use crate::theme::{self, Face};
use crate::workspace::Row;
use crate::{
    left,
    pages::fit::{BOARD, CARD, COLUMN_GAP, COLUMN_PADDING, FAN_GAP, Others, PADDING, fit},
};

/// The widest a stage message runs.
const MESSAGE_WIDTH: f32 = 380.;
/// The height of a ready graphics card's bar block.
const BAR_HEIGHT: f32 = 26.;
/// How far the stage sits in from the centre's edges when the theme frames it.
const STAGE_INSET: f32 = 12.;
/// The width a motherboard's strips are drawn in when it has the stage to itself.
const STRIPS_WIDTH: f32 = 420.;

/// Returns the stage's size in `window`: the centre less the docks, the bars and rows around
/// it, and the frame's inset on each side when the theme insets the stage.
fn area(screen: &Lights, window: &Window, frame: StageFrame) -> (f32, f32) {
    let viewport = window.viewport_size();
    let right = match screen.right.shown {
        DockShown::Open => f32::from(screen.right.width) + 1.,
        DockShown::Closed => 0.,
    };
    let left = f32::from(left::width(screen)) + 1.;
    let inset = match frame {
        StageFrame::Edge => 0.,
        StageFrame::Inset => 2. * STAGE_INSET,
    };
    let chrome = theme::TITLEBAR + theme::TAB_BAR + theme::TOOLBAR + theme::STATUS_BAR;
    (
        f32::from(viewport.width) - left - right - inset,
        f32::from(viewport.height - chrome) - inset,
    )
}

/// Returns one port column: three fans of zone `index` of `device`, its label under it, an
/// accent outline when the tree has the port selected; clicking selects the port.
fn port(
    screen: &Lights,
    device: &Device,
    index: usize,
    fan: f32,
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    let id = device.id();
    let row = Row::Zone(id, index);
    let shown = match device.status() {
        Status::Unsupported => Shown::Outline,
        Status::Ready | Status::NeedsSetup => Shown::Lit,
    };
    let zone = device.zones().get(index);
    let count = zone.map_or(0, model::fans);
    let height = FAN_GAP.mul_add(
        leds::count_f32(count.saturating_sub(1)),
        fan * leds::count_f32(count),
    );
    let art = leds::painter(screen.model.clone(), id, move |live, bounds, window| {
        let Some(part) = live.zones().get(index) else {
            return;
        };
        for (slot, rings) in leds::fans(part).enumerate() {
            let y = (fan + FAN_GAP).mul_add(leds::count_f32(slot), fan / 2.);
            leds::paint_fan(
                bounds.origin + point(px(fan / 2.), px(y)),
                fan,
                rings,
                shown,
                window,
            );
        }
    })
    .w(px(fan))
    .h(px(height));
    let name = zone.map_or_else(String::new, |zone| zone.name().to_owned());
    div()
        .id(ElementId::NamedInteger(
            "stage-port".into(),
            u64::try_from(index).unwrap_or(0),
        ))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .p(px(COLUMN_PADDING))
        .rounded(theme::RADIUS_POPOVER)
        .border(theme::HAIRLINE)
        .border_color(gpui_kit::transparent_black())
        .when(screen.row == row, |column| {
            column.border_color(tint(screen.accent))
        })
        .map(|column| selecting(column, row, cx))
        .child(art)
        .child(
            Face::Small
                .apply(div(), cx)
                .text_color(pal(cx).text_3)
                .child(name),
        )
}

/// Returns `element` clickable to select tree row `row`.
fn selecting(element: Stateful<Div>, row: Row, cx: &Context<'_, Lights>) -> Stateful<Div> {
    element
        .cursor_pointer()
        .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
            cx.stop_propagation();
            this.select(row, win, cx);
        }))
}

/// Returns `element` as a plain block on the stage: panel fill, hairline, popover corners.
fn block(element: Div, cx: &App) -> Div {
    element
        .p(theme::SPACE_12 + theme::SPACE_4)
        .rounded(theme::RADIUS_POPOVER)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .bg(pal(cx).panel)
}

/// Returns a dashed placeholder of `area` for `device`, which is not drawn: its name and the
/// badge saying why.
fn placeholder(area: (f32, f32), device: &Device, cx: &App) -> Div {
    let why =
        badge::for_status(device.status()).map(|(kind, words)| badge(kind, words, Dot::Hidden, cx));
    Face::Small
        .apply(div(), cx)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(theme::SPACE_6)
        .w(px(area.0))
        .h(px(area.1))
        .p(theme::SPACE_8)
        .rounded(theme::RADIUS_POPOVER)
        .border(theme::HAIRLINE)
        .border_dashed()
        .border_color(pal(cx).border)
        .text_center()
        .child(model::friendly_name(device))
        .children(why)
}

/// Returns a device's strips as labelled rows of dots, `width` wide.
fn strips(screen: &Lights, device: &Device, width: f32, cx: &App) -> Div {
    let rows = device
        .zones()
        .iter()
        .enumerate()
        .filter(|(_, zone)| matches!(zone.topology(), Topology::Strip(_)))
        .map(|(index, zone)| {
            let dots = leds::painter(
                screen.model.clone(),
                device.id(),
                move |live, bounds, window| {
                    if let Some(part) = live.zones().get(index) {
                        let at = point(bounds.origin.x, bounds.center().y);
                        leds::paint_strip(
                            part.leds(),
                            at,
                            f32::from(bounds.size.width),
                            Shown::Lit,
                            window,
                        );
                    }
                },
            )
            .w(px(width))
            .h(px(12.));
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    Face::Small
                        .apply(div(), cx)
                        .text_color(pal(cx).text_3)
                        .child(zone.name().to_owned()),
                )
                .child(dots)
        });
    div().flex().flex_col().gap(px(14.)).children(rows)
}

/// Returns a single-colour device as one flat bar, `area` in size.
fn bar(screen: &Lights, device: &Device, area: (f32, f32)) -> AnyElement {
    let shown = device.status();
    leds::painter(
        screen.model.clone(),
        device.id(),
        move |device, bounds, window| {
            let led = device
                .zones()
                .iter()
                .find_map(|zone| zone.leds().first().copied());
            let bar = Bounds::centered_at(bounds.center(), size(bounds.size.width, px(8.)));
            leds::paint_bar(led.filter(|_| shown != Status::Unsupported), bar, window);
        },
    )
    .w(px(area.0))
    .h(px(area.1))
    .into_any_element()
}

/// Returns a device group that selects the device when clicked.
fn group(device: &Device, content: impl IntoElement, cx: &Context<'_, Lights>) -> AnyElement {
    let row = Row::Device(device.id());
    div()
        .id(ElementId::NamedInteger(
            "stage-device".into(),
            u64::from(device.id().get()),
        ))
        .flex()
        .gap(px(COLUMN_GAP))
        .map(|group| selecting(group, row, cx))
        .child(content)
        .into_any_element()
}

/// Returns `device` drawn in place beside others: a hub's ports, or a compact board or card.
fn compact(
    screen: &Lights,
    device: &Device,
    fan: f32,
    board: (f32, f32),
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let content: AnyElement = match (device.kind, device.status()) {
        (DeviceKind::FanHub, _) => div()
            .flex()
            .gap(px(COLUMN_GAP))
            .children((0..device.zones().len()).map(|index| port(screen, device, index, fan, cx)))
            .into_any_element(),
        (DeviceKind::Motherboard, Status::Ready) => {
            strips(screen, device, board.0, cx).into_any_element()
        }
        (
            DeviceKind::Motherboard | DeviceKind::Graphics,
            Status::NeedsSetup | Status::Unsupported,
        ) => {
            let area = if device.kind == DeviceKind::Graphics {
                CARD
            } else {
                board
            };
            placeholder(area, device, cx).into_any_element()
        }
        (DeviceKind::Graphics, Status::Ready) => bar(screen, device, (CARD.0, BAR_HEIGHT)),
    };
    group(device, content, cx)
}

/// Returns a message on the stage: a heading over an empty state, in a plain panel block.
fn message(title: &'static str, line: String, action: Option<Button>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_6)
        .max_w(px(MESSAGE_WIDTH))
        .map(|element| block(element, cx))
        .child(Face::Title.apply(div(), cx).child(title))
        .child(empty_state(line, action, cx))
}

/// Returns the stage with no devices: three empty fan outlines and what to check.
fn empty(fan: f32, cx: &Context<'_, Lights>) -> Div {
    let slots = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            for slot in 0..3_u16 {
                let y = (fan + FAN_GAP).mul_add(f32::from(slot), fan / 2.);
                leds::paint_fan(
                    bounds.origin + point(px(fan / 2.), px(y)),
                    fan,
                    (&[], &[]),
                    Shown::Outline,
                    window,
                );
            }
        },
    )
    .w(px(fan))
    .h(px(FAN_GAP.mul_add(2., fan * 3.)));
    let again = button(
        "look-again",
        "Look again",
        (Variant::Ghost, Height::Compact),
        Some(IconName::RefreshCw),
        cx,
    )
    .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.look_again(win, cx)));
    let sentence = "Check that the hub's USB cable reaches the motherboard.".to_owned();
    div()
        .flex()
        .items_center()
        .gap(px(40.))
        .child(slots)
        .child(message("No lights found", sentence, Some(again), cx))
}

/// Returns one device with the stage to itself: its ports, its strips, its bar, its LED count
/// form, or why it cannot be drawn.
fn alone(
    screen: &Lights,
    device: &Device,
    (width, height): (f32, f32),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let form = screen
        .setup
        .as_ref()
        .filter(|form| form.device() == device.id());
    if let Some(form) = form {
        let heading = match device.status() {
            Status::NeedsSetup => "Needs LED counts",
            Status::Ready | Status::Unsupported => "LED counts",
        };
        return div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_12)
            .map(|element| block(element, cx))
            .child(
                Face::Title
                    .apply(div(), cx)
                    .text_color(if device.status() == Status::NeedsSetup {
                        pal(cx).warn
                    } else {
                        pal(cx).text
                    })
                    .child(heading),
            )
            .child(setup::form(form, window, cx))
            .into_any_element();
    }
    match (device.kind, device.status()) {
        (_, Status::Unsupported) => message(
            "Not supported yet",
            format!(
                "Aurion sees this {} but can't set its lights yet.",
                model::short_name(device.kind)
            ),
            None,
            cx,
        )
        .into_any_element(),
        (DeviceKind::FanHub, _) => {
            let fan = fit((width, height), device.zones().len(), 0).fan;
            compact(screen, device, fan, BOARD, cx)
        }
        (DeviceKind::Motherboard, _) => group(device, strips(screen, device, STRIPS_WIDTH, cx), cx),
        (DeviceKind::Graphics, _) => group(device, bar(screen, device, (STRIPS_WIDTH, 40.)), cx),
    }
}

/// Returns every device in place as [`fit`] arranges them: the hubs' ports, and the other
/// devices at their side, in a row under them, or in a column under them.
fn all(screen: &Lights, (width, height): (f32, f32), cx: &Context<'_, Lights>) -> AnyElement {
    let list = screen.model.read(cx);
    let (hubs, others): (Vec<&Device>, Vec<&Device>) = list
        .devices()
        .iter()
        .partition(|device| device.kind == DeviceKind::FanHub);
    let ports = hubs.iter().map(|hub| hub.zones().len()).sum();
    let arranged = fit((width, height), ports, others.len());
    let (fan, board) = (arranged.fan, arranged.board());
    let side = match arranged.others {
        Others::Row => div().flex().items_center(),
        Others::Absent | Others::Beside | Others::Column => div().flex().flex_col().items_center(),
    };
    let side = side.gap(px(FAN_GAP)).children(
        others
            .into_iter()
            .map(|device| compact(screen, device, fan, board, cx)),
    );
    let hubs = hubs
        .into_iter()
        .map(|hub| compact(screen, hub, fan, board, cx));
    let base = match arranged.others {
        Others::Absent | Others::Beside => div().flex().items_center(),
        Others::Row | Others::Column => div().flex().flex_col().items_center(),
    };
    base.gap(px(COLUMN_GAP))
        .children(hubs)
        .child(side)
        .into_any_element()
}

/// Returns the stage for `pick`.
pub(crate) fn stage(
    screen: &Lights,
    pick: Pick,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let list = screen.model.read(cx);
    let palette = pal(cx);
    let (width, height) = area(screen, window, palette.frame);
    let content: AnyElement = match pick {
        _ if list.devices().is_empty() => {
            empty(fit((width, height), 1, 0).fan, cx).into_any_element()
        }
        Pick::Device(id) => match list.get(id) {
            Some(device) => alone(screen, device, (width, height), window, cx),
            None => div().into_any_element(),
        },
        Pick::All => all(screen, (width, height), cx),
    };
    let stage = div()
        .id("stage")
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .p(px(PADDING))
        .bg(palette.stage)
        .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.select(Row::All, win, cx)))
        .child(content);
    let frame = div()
        .size_full()
        .min_h(px(height))
        .flex()
        .bg(palette.center);
    match palette.frame {
        StageFrame::Edge => frame.child(stage).into_any_element(),
        StageFrame::Inset => frame
            .p(px(STAGE_INSET))
            .child(
                stage
                    .rounded(px(8.))
                    .border(theme::HAIRLINE)
                    .border_color(palette.border_strong),
            )
            .into_any_element(),
    }
}
