//! The stage: the selected lights drawn flat on a dark ground, in the layout the hardware has.
//!
//! A device that lights is drawn from its zones: a column of fans for each zone of fans, side
//! by side, and under them a labelled row for each strip (its dots) and each single light (a
//! bar). A device that is not drawn is a placeholder saying why; one that needs setup shows its
//! LED count form when it has the stage to itself, and one Aurion cannot drive says so. Every
//! block is sized by [`fit`], which arranges them to fit the stage.

use std::rc::Rc;

use aurion_core::Rgb8;
use aurion_proto::{Device, Status, Topology, Zone};
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, ElementId, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Rgba, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point, px, size,
};

use crate::app::Lights;
use crate::colour;
use crate::kit::{
    badge::{self, badge},
    button::{Height, Variant, button},
    empty::empty_state,
};
use crate::leds::{self, Shown};
use crate::model::{self, Pick};
use crate::pages::fit::{
    self, COLUMN_GAP, COLUMN_PADDING, FAN_GAP, LABEL_GAP, LINE, Others, PADDING, PLACEHOLDER,
    ROW_ART, ROW_GAP, ROW_LABEL_GAP, ROW_WIDTH, Room, Shape,
};
use crate::palette::{Palette, on_stage, pal, stage_palette};
use crate::theme::{self, Face};
use crate::workspace::Row;
use crate::{centre, setup};

/// The widest a stage message runs.
const MESSAGE_WIDTH: f32 = 380.;
/// The height of a single light's bar.
const BAR_HEIGHT: f32 = 8.;

/// Returns a zone's name as a label in the third text colour.
fn label(zone: &Zone, cx: &App) -> Div {
    Face::Small
        .apply(div(), cx)
        .h(px(LINE))
        .text_color(label_ink(pal(cx)))
        .child(zone.name().to_owned())
}

/// Returns the colour of a zone's label on the stage under `palette`: the stage palette's
/// third text colour, so a light theme's grey never sits on the dark stage.
fn label_ink(palette: &Palette) -> Rgba {
    stage_palette(palette).text_3
}

/// Paints a column of fans `fan` across from `top_left` down, one per pair of `rings`, shown as
/// `shown` says.
fn paint_column<'a>(
    top_left: Point<Pixels>,
    fan: f32,
    (rings, shown): (impl Iterator<Item = (&'a [Rgb8], &'a [Rgb8])>, Shown),
    window: &mut Window,
) {
    for (slot, pair) in rings.enumerate() {
        let y = (fan + FAN_GAP).mul_add(leds::count_f32(slot), fan / 2.);
        leds::paint_fan(
            top_left + point(px(fan / 2.), px(y)),
            fan,
            pair,
            shown,
            window,
        );
    }
}

/// Returns the port column of zone `index` of `device`: its `fans` fans `fan` across with its
/// label under them, an accent outline when the tree has the port selected; clicking selects
/// the port.
fn port(
    screen: &Lights,
    (device, index, zone): (&Device, usize, &Zone),
    (fans, fan): (usize, f32),
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    let row = Row::Zone(device.id(), index);
    let (width, height) = fit::column(fan, fans);
    let art = leds::painter(&screen.live, device, move |live, bounds, window| {
        let Some(part) = live.zones().get(index) else {
            return;
        };
        let rings = part.topology().fan_rings(part.leds());
        paint_column(bounds.origin, fan, (rings, Shown::Lit), window);
    })
    .w(px(fan))
    .flex_1();
    div()
        .id(ElementId::NamedInteger(
            "stage-port".into(),
            u64::try_from(index).unwrap_or(0),
        ))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(LABEL_GAP))
        .w(px(width))
        .h(px(height))
        .p(px(COLUMN_PADDING))
        .rounded(theme::RADIUS_CARD)
        .border(theme::HAIRLINE)
        .border_color(gpui_kit::transparent_black())
        .when(screen.row == row, |column| {
            column.border_color(colour::to_hsla(screen.accent))
        })
        .map(|column| selecting(column, row, cx))
        .child(art)
        .child(label(zone, cx))
}

/// Returns the labelled row of zone `index` of `device`, `width` wide: a strip's dots or a
/// single light's bar.
fn row(
    screen: &Lights,
    (device, index, zone): (&Device, usize, &Zone),
    width: f32,
    cx: &App,
) -> Div {
    let art = leds::painter(&screen.live, device, move |live, bounds, window| {
        let Some(part) = live.zones().get(index) else {
            return;
        };
        match part.topology() {
            Topology::Strip(_) => {
                let at = point(bounds.origin.x, bounds.center().y);
                let across = f32::from(bounds.size.width);
                leds::paint_strip(part.leds(), at, across, Shown::Lit, window);
            }
            Topology::Single => {
                let bar = size(bounds.size.width, px(BAR_HEIGHT));
                let led = part.leds().first().copied();
                leds::paint_bar(led, Bounds::centered_at(bounds.center(), bar), window);
            }
            Topology::Fans { .. } => {}
        }
    })
    .w(px(width))
    .h(px(ROW_ART));
    div()
        .flex()
        .flex_col()
        .gap(px(ROW_LABEL_GAP))
        .child(label(zone, cx))
        .child(art)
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
        .rounded(theme::RADIUS_CARD)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .bg(pal(cx).panel)
}

/// What a press on a device's block on the stage does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    /// Selects the device: its drawing, or the LED count form of one that needs setup.
    Opens,
    /// Nothing of its own; the block is inert, since Aurion cannot set the device's lights.
    Inert,
}

/// Returns what a press on the block of a device in `status` does.
const fn reach(status: Status) -> Reach {
    match status {
        Status::Ready | Status::NeedsSetup => Reach::Opens,
        Status::Unsupported => Reach::Inert,
    }
}

/// Returns the dashed placeholder of `device`, which is not drawn: its name and the badge.
///
/// It fills while the pointer is over its block's `group` when a press on it does something
/// (`reach`); the block, which has an id, is what tells the hover.
fn placeholder(device: &Device, (reach, group): (Reach, SharedString), cx: &App) -> Div {
    let why = badge::for_status(device.status()).map(|(kind, words)| badge(kind, words, cx));
    let block = Face::Small
        .apply(div(), cx)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(theme::SPACE_6)
        .w(px(PLACEHOLDER.0))
        .h(px(PLACEHOLDER.1))
        .p(theme::SPACE_8)
        .rounded(theme::RADIUS_CARD)
        .border(theme::HAIRLINE)
        .border_dashed()
        .border_color(pal(cx).border_strong)
        .bg(pal(cx).panel)
        .text_center();
    match reach {
        Reach::Opens => block.cursor_pointer().group_hover(group, |style| {
            style.bg(pal(cx).elevated).border_color(pal(cx).control)
        }),
        Reach::Inert => block,
    }
    .child(model::friendly_name(device))
    .children(why)
}

/// Returns `device` as `shape` says, fans `fan` across and rows `row_width` wide, in a block
/// of [`Shape::size`] that selects the device when clicked.
fn device_block(
    screen: &Lights,
    (device, shape): (&Device, &Shape),
    (fan, row_width): (f32, f32),
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let (width, height) = shape.size(fan, row_width);
    let reach = reach(device.status());
    let group = SharedString::from(format!("stage-device-{}", device.id().get()));
    let content = match shape {
        Shape::Placeholder => placeholder(device, (reach, group.clone()), cx),
        Shape::Drawn { columns, .. } => {
            let mut fans = columns.iter().copied();
            let mut ports = Vec::new();
            let mut rows = Vec::new();
            for (index, zone) in device.zones().iter().enumerate() {
                let at = (device, index, zone);
                match zone.topology() {
                    Topology::Fans { .. } => {
                        let count = fans.next().unwrap_or(0);
                        ports.push(port(screen, at, (count, fan), cx));
                    }
                    Topology::Strip(_) | Topology::Single => {
                        rows.push(row(screen, at, row_width, cx));
                    }
                }
            }
            let ports =
                (!ports.is_empty()).then(|| div().flex().gap(px(COLUMN_GAP)).children(ports));
            let rows =
                (!rows.is_empty()).then(|| div().flex().flex_col().gap(px(ROW_GAP)).children(rows));
            div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(ports)
                .children(rows)
        }
    };
    div()
        .id(ElementId::NamedInteger(
            "stage-device".into(),
            u64::from(device.id().get()),
        ))
        .group(group)
        .flex_shrink_0()
        .w(px(width))
        .h(px(height))
        .map(|group| match reach {
            Reach::Opens => selecting(group, Row::Device(device.id()), cx),
            Reach::Inert => group,
        })
        .child(content)
        .into_any_element()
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

/// Returns the quiet button `id` that searches for devices again, under a page's empty state.
pub(crate) fn look_again(id: &'static str, cx: &Context<'_, Lights>) -> Button {
    button(
        id,
        "Look again",
        (Variant::Ghost, Height::Compact),
        Some(IconName::RefreshCw),
        cx,
    )
    .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.look_again(win, cx)))
}

/// Returns the stage with no devices: what to check, alone in the middle.
fn empty(cx: &Context<'_, Lights>) -> Div {
    let again = look_again("look-again", cx);
    let sentence = "Check that the hub's USB cable reaches the motherboard.".to_owned();
    message("No lights found", sentence, Some(again), cx)
}

/// Returns `device`'s LED count form in a block that keeps its clicks from the stage.
fn count_form(
    screen: &Lights,
    device: &Device,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Option<AnyElement> {
    let form = screen
        .setup
        .as_ref()
        .filter(|form| form.device() == device.id())?;
    let (heading, ink) = match device.status() {
        Status::NeedsSetup => ("Needs LED counts", pal(cx).warn),
        Status::Ready | Status::Unsupported => ("LED counts", pal(cx).text),
    };
    let area = Rc::clone(&screen.form_area);
    let block = div()
        .relative()
        .flex()
        .flex_col()
        .gap(theme::SPACE_12)
        .map(|element| block(element, cx))
        .child(
            canvas(move |bounds, _, _| area.set(Some(bounds)), |_, (), _, _| {})
                .absolute()
                .inset_0(),
        )
        .child(Face::Title.apply(div(), cx).text_color(ink).child(heading))
        .child(setup::form((form, screen.model.read(cx)), window, cx));
    Some(block.into_any_element())
}

/// What a click that reaches the stage does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StageClick {
    /// Selects All lights, closing an open LED count form.
    SelectAll,
    /// Keeps the open LED count form and what was typed in it.
    KeepForm,
}

/// Returns what a click at `at` on the stage does, with the open LED count form at `form`:
/// inside the form it keeps it, anywhere else it selects All lights.
fn stage_click(at: Point<Pixels>, form: Option<Bounds<Pixels>>) -> StageClick {
    if form.is_some_and(|form| form.contains(&at)) {
        StageClick::KeepForm
    } else {
        StageClick::SelectAll
    }
}

/// Returns one device with the stage of `area` to itself, and whether it fits: its LED count
/// form while it is open, why it cannot be drawn, or its drawing at the largest size that
/// fits.
fn alone(
    screen: &Lights,
    device: &Device,
    area: (f32, f32),
    window: &Window,
    cx: &Context<'_, Lights>,
) -> (AnyElement, Room) {
    if let Some(form) = count_form(screen, device, window, cx) {
        return (form, Room::Fits);
    }
    match device.status() {
        Status::Unsupported => message(
            "Not supported yet",
            format!(
                "Aurion sees this {} but can't set its lights yet.",
                model::short_name(device.kind)
            ),
            None,
            cx,
        )
        .map(|message| (message.into_any_element(), Room::Fits)),
        Status::Ready | Status::NeedsSetup => {
            let shape = fit::shape(device);
            let arranged = fit::fit(area, std::slice::from_ref(&shape));
            let sizes = (arranged.fan, ROW_WIDTH.1);
            (
                device_block(screen, (device, &shape), sizes, cx),
                arranged.room,
            )
        }
    }
}

/// Returns every device in place as [`fit::fit`] arranges them on the stage of `area`, and
/// whether they fit.
///
/// The devices with fans go side by side, and the others at their side, in a row under them,
/// or in a column under them.
fn all(screen: &Lights, area: (f32, f32), cx: &Context<'_, Lights>) -> (AnyElement, Room) {
    let list = screen.model.read(cx);
    let shapes: Vec<Shape> = list.devices().iter().map(fit::shape).collect();
    let arranged = fit::fit(area, &shapes);
    let sizes = (arranged.fan, ROW_WIDTH.0);
    let (with_fans, without): (Vec<_>, Vec<_>) = list
        .devices()
        .iter()
        .zip(&shapes)
        .partition(|(_, shape)| shape.has_fans());
    let side = match arranged.others {
        Others::Row => div().flex().items_center(),
        Others::Absent | Others::Beside | Others::Column => div().flex().flex_col().items_center(),
    };
    let side = side.gap(px(FAN_GAP)).children(
        without
            .into_iter()
            .map(|placed| device_block(screen, placed, sizes, cx)),
    );
    let base = match arranged.others {
        Others::Absent | Others::Beside => div().flex().items_center(),
        Others::Row | Others::Column => div().flex().flex_col().items_center(),
    };
    let content = base
        .gap(px(COLUMN_GAP))
        .child(
            div().flex().gap(px(COLUMN_GAP)).children(
                with_fans
                    .into_iter()
                    .map(|placed| device_block(screen, placed, sizes, cx)),
            ),
        )
        .child(side)
        .into_any_element();
    (content, arranged.room)
}

/// Returns the stage for `pick`.
pub(crate) fn stage(
    screen: &Lights,
    pick: Pick,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let list = screen.model.read(cx);
    let area = centre::body(screen, window);
    let (content, room) = on_stage(cx, || match pick {
        _ if list.devices().is_empty() => (empty(cx).into_any_element(), Room::Fits),
        Pick::Device(id) => match list.get(id) {
            Some(device) => alone(screen, device, area, window, cx),
            None => (div().into_any_element(), Room::Fits),
        },
        Pick::All => all(screen, area, cx),
    });
    let stage = div()
        .id("stage")
        .size_full()
        .overflow_scroll()
        .track_scroll(&screen.stage_scroll)
        .flex()
        .p(px(PADDING))
        .on_click(cx.listener(|this, event: &ClickEvent, win, cx| {
            match stage_click(event.position(), this.form_area.get()) {
                StageClick::SelectAll => this.select(Row::All, win, cx),
                StageClick::KeepForm => {}
            }
        }))
        .child(div().m_auto().child(content));
    let bar = match room {
        Room::Fits => Scrollbar::new(&screen.stage_scroll),
        Room::Scrolls => Scrollbar::new(&screen.stage_scroll).mode(ScrollbarMode::Always),
    };
    div()
        .relative()
        .size_full()
        .min_h(px(area.1))
        .overflow_hidden()
        .child(stage)
        .child(div().absolute().inset_0().child(bar.viewport_from_layout()))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the zone label's colour on the stage: the dark stage palette's in a light theme,
    /// the theme's own in a dark one.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn zone_labels_take_the_stage_palette() {
        let grey = |value: f32| Rgba {
            r: value / 255.,
            g: value / 255.,
            b: value / 255.,
            a: 1.,
        };
        assert_eq!(label_ink(&crate::palette::LIGHT), grey(153.));
        assert_eq!(label_ink(&crate::palette::DARK), grey(153.));
        assert_eq!(label_ink(&crate::palette::BLACK), grey(143.));
    }

    /// Checks what a press on a device's block does: a device that needs setup opens like a
    /// ready one, one Aurion cannot drive is inert.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_a_device_aurion_drives_opens_from_the_stage() {
        assert_eq!(reach(Status::NeedsSetup), Reach::Opens);
        assert_eq!(reach(Status::Ready), Reach::Opens);
        assert_eq!(reach(Status::Unsupported), Reach::Inert);
    }

    /// Checks every sample device's block on All lights against its reach.
    ///
    /// The drawn hub and the board's setup placeholder open, the card's placeholder is inert;
    /// a drawn block is always a ready device's, so taking its reach from the status keeps it
    /// opening.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_sample_block_reaches_as_its_status_says() {
        let list = crate::sample::devices().unwrap();
        let blocks: Vec<(bool, Reach)> = list
            .devices()
            .iter()
            .map(|device| {
                let drawn = matches!(fit::shape(device), Shape::Drawn { .. });
                (drawn, reach(device.status()))
            })
            .collect();
        assert_eq!(
            blocks,
            [
                (true, Reach::Opens),
                (false, Reach::Opens),
                (false, Reach::Inert)
            ]
        );
    }

    /// Checks a click on the stage with the count form open at 100, 50, 200 by 120: inside the
    /// form, at its corner too, it keeps the form; outside it, or with no form, it selects All
    /// lights.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_click_in_the_count_form_keeps_it() {
        let form = Some(Bounds::new(
            point(px(100.), px(50.)),
            size(px(200.), px(120.)),
        ));
        let at = |x: f32, y: f32| point(px(x), px(y));
        assert_eq!(stage_click(at(150., 90.), form), StageClick::KeepForm);
        assert_eq!(stage_click(at(100., 50.), form), StageClick::KeepForm);
        assert_eq!(stage_click(at(310., 90.), form), StageClick::SelectAll);
        assert_eq!(stage_click(at(150., 20.), form), StageClick::SelectAll);
        assert_eq!(stage_click(at(150., 90.), None), StageClick::SelectAll);
    }
}
