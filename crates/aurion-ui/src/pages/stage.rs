//! The stage: the selected lights drawn as the hardware they are, on a dark ground, with no
//! page title.
//!
//! A device that lights is drawn from its zones: a row of fans for each port, stacked down,
//! named at their left when the device has the stage to itself, and under them a labelled row
//! for each strip (its dots) and each single light (a bar). A port picked in the tree has the
//! stage to itself, its fans as large as they fit. A device that needs its LED counts shows
//! its headers as strips of unknown length and the one fault line with its action, or its
//! count form when it has the stage to itself; one Aurion cannot drive is a dimmed card saying
//! so. Every block is sized by [`fit`], which arranges them to fit the stage.

use std::rc::Rc;

use aurion_proto::{Device, DeviceKind, Status, Topology, Zone};
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, ElementId, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Rgba, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, img, point, px, size,
};

use crate::app::Lights;
use crate::art;
use crate::hardware;
use crate::icons::icon;
use crate::kit::button::{Height, Variant, button};
use crate::leds::{self, Shown};
use crate::model::{self, Pick};
use crate::pages::fit::{
    self, COLUMN_GAP, FAN_GAP, LINE, Labels, OTHERS_GAP, Others, PADDING, PORT_LABEL,
    PORT_LABEL_GAP, ROW_ART, ROW_GAP, ROW_LABEL_GAP, ROW_WIDTH, Room, Shape,
};
use crate::palette::{Palette, on_stage, pal, stage_palette};
use crate::service::Link;
use crate::theme::{self, Face};
use crate::workspace::Row;
use crate::{centre, setup};

/// The height of a header strip's pieces of unknown length.
const UNKNOWN_HEIGHT: f32 = 10.;
/// The side of a header strip's known stub.
const UNKNOWN_STUB: f32 = 16.;
/// The length of a header strip's first piece.
const UNKNOWN_BAR: f32 = 60.;
/// The lengths of a header strip's hollow pieces, shorter and shorter.
const UNKNOWN_PIECES: [f32; 3] = [22., 16., 10.];
/// The width of a header's name before its strip.
const HEADER_LABEL: f32 = 74.;
/// How much of its outline the card Aurion has no driver for keeps: it is dimmed.
const CARD_DIM: f32 = 0.6;
/// The card's height, under which its line sits.
const CARD_HEIGHT: f32 = 114.;
/// The card's top bar, its length.
const CARD_BAR: f32 = 176.;
/// The size of a fan drawn on the card.
const CARD_FAN: f32 = 76.;
/// The size of a hub drawn on the card's fans.
const CARD_HUB: f32 = 16.;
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

/// Returns the drawings of the rings of `zone`'s fans, built once for its layout.
///
/// Every fan of a zone has the same rings, so one drawing serves them all; a fan whose LEDs do
/// not match it, a zone changed under the drawing, is left unlit until the next layout.
fn fan_art(zone: &Zone) -> hardware::FanArt {
    let (inner, outer) = zone
        .topology()
        .fan_rings(zone.leds())
        .next()
        .map_or((0, 0), |(inner, outer)| (inner.len(), outer.len()));
    hardware::FanArt::new(inner, outer)
}

/// Returns the row of zone `index` of `device`: its `fans` fans `fan` across side by side, the
/// port's name at their left when `labels` names it; clicking selects the port.
fn port(
    screen: &Lights,
    (device, index, zone): (&Device, usize, &Zone),
    (fans, fan, labels): (usize, f32, Labels),
    cx: &Context<'_, Lights>,
) -> Stateful<Div> {
    let row = Row::Zone(device.id(), index);
    let (width, height) = fit::port_row(fan, fans);
    let pitch = fan + FAN_GAP;
    let bodies = canvas(
        |_, _, _| {},
        move |bounds, (), window, app| {
            for slot in 0..fans {
                let x = pitch * leds::count_f32(slot);
                hardware::paint_body(bounds.origin + point(px(x), px(0.)), fan, window, app);
            }
        },
    )
    .absolute()
    .inset_0();
    let art = fan_art(zone);
    let rings = leds::painter(&screen.live, device, move |live, bounds, window, app| {
        let Some(part) = live.zones().get(index) else {
            return;
        };
        for (slot, (inner, outer)) in part.topology().fan_rings(part.leds()).enumerate() {
            if !art.fits(inner.len(), outer.len()) {
                continue;
            }
            let x = pitch.mul_add(leds::count_f32(slot), fan / 2.);
            let centre = bounds.origin + point(px(x), px(fan / 2.));
            hardware::paint_rings((centre, fan), (inner, outer), &art, window, app);
        }
    })
    .absolute()
    .inset_0();
    let name = match labels {
        Labels::Named => Some(
            Face::Small
                .apply(div(), cx)
                .flex_shrink_0()
                .w(px(PORT_LABEL))
                .text_right()
                .text_color(label_ink(pal(cx)))
                .child(zone.name().to_owned()),
        ),
        Labels::Bare => None,
    };
    div()
        .id(ElementId::NamedInteger(
            "stage-port".into(),
            u64::try_from(index).unwrap_or(0),
        ))
        .flex()
        .items_center()
        .gap(px(PORT_LABEL_GAP))
        .children(name)
        .child(
            div()
                .relative()
                .w(px(width))
                .h(px(height))
                .child(bodies)
                .child(rings),
        )
        .map(|port| selecting(port, row, cx))
}

/// Returns the labelled row of zone `index` of `device`, `width` wide: a strip's dots or a
/// single light's bar.
fn row(
    screen: &Lights,
    (device, index, zone): (&Device, usize, &Zone),
    width: f32,
    cx: &App,
) -> Div {
    let art = leds::painter(&screen.live, device, move |live, bounds, window, _| {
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
        Status::Ready | Status::NeedsSetup | Status::Faulted(_) => Reach::Opens,
        Status::Unsupported => Reach::Inert,
    }
}

/// Returns one header strip of unknown length: the stub that is known, then hollow pieces
/// for the length nobody has entered.
fn unknown_strip() -> Div {
    let piece = |width: f32| {
        div()
            .w(px(width))
            .h(px(UNKNOWN_HEIGHT))
            .rounded(px(UNKNOWN_HEIGHT / 3.))
            .border(theme::HAIRLINE)
            .border_color(theme::STAGE_LINE)
    };
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_8 + theme::SPACE_2)
        .child(
            div()
                .size(px(UNKNOWN_STUB))
                .rounded(px(UNKNOWN_HEIGHT / 3.))
                .bg(theme::FAN_EDGE),
        )
        .child(
            div()
                .w(px(UNKNOWN_BAR))
                .h(px(UNKNOWN_HEIGHT))
                .rounded(px(UNKNOWN_HEIGHT / 3.))
                .bg(theme::FAN_EDGE),
        )
        .children(UNKNOWN_PIECES.map(piece))
}

/// Returns a device that needs its LED counts: each header named, as a strip of unknown
/// length, then the one fault line and its action, which opens the count form.
fn unset(device: &Device, cx: &Context<'_, Lights>) -> Div {
    let id = device.id();
    let headers = device.zones().iter().map(|zone| {
        div()
            .flex()
            .items_center()
            .h(px(fit::HEADER_PITCH))
            .child(
                Face::Small
                    .apply(div(), cx)
                    .w(px(HEADER_LABEL))
                    .text_color(label_ink(pal(cx)))
                    .child(zone.name().to_owned()),
            )
            .child(unknown_strip())
    });
    let action = button(
        ElementId::NamedInteger("set-counts".into(), u64::from(id.get())),
        "Set LED counts",
        (Variant::Secondary, Height::Compact),
        None,
        cx,
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
        cx.stop_propagation();
        this.open_setup(id, win, cx);
    }));
    let fault = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_12)
        .mt(px(fit::FAULT_ROOM - f32::from(theme::COMPACT) - LINE))
        .child(
            Face::Small
                .apply(div(), cx)
                .flex()
                .items_center()
                .gap(theme::SPACE_6)
                .text_color(pal(cx).warn)
                .child(icon(IconName::TriangleAlert, theme::ICON))
                .child("LED counts not set"),
        )
        .child(action);
    div().flex().flex_col().children(headers).child(fault)
}

/// How a device Aurion has no driver for is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Silhouette {
    /// A graphics card: a bar and three fans in its outline.
    Card,
    /// Only its outline, for a kind whose look the app does not know.
    Outline,
}

/// Returns how a device of `kind` with no driver is drawn: as a card when it is a graphics
/// card, and as a bare outline otherwise, so no hardware the app does not know is drawn.
const fn silhouette(kind: DeviceKind) -> Silhouette {
    match kind {
        DeviceKind::Graphics => Silhouette::Card,
        DeviceKind::FanHub | DeviceKind::Motherboard => Silhouette::Outline,
    }
}

/// Returns `device`, which Aurion has no driver for, dimmed: a graphics card with its three
/// fans, any other kind as its outline alone, and the line that says so in the device's own
/// short word.
fn no_driver(device: &Device, cx: &App) -> Div {
    let fan = || {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(CARD_FAN))
            .rounded(px(CARD_FAN / 2.))
            .border(theme::HAIRLINE)
            .border_color(theme::FAN_EDGE)
            .child(
                div()
                    .size(px(CARD_HUB))
                    .rounded(px(CARD_HUB / 2.))
                    .bg(theme::FAN_EDGE),
            )
    };
    let card = div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_4)
        .w(px(fit::OTHER_WIDTH))
        .h(px(CARD_HEIGHT))
        .p(theme::SPACE_8 + theme::SPACE_2)
        .rounded(theme::RADIUS)
        .border(theme::HAIRLINE)
        .border_color(theme::FAN_EDGE)
        .when(silhouette(device.kind) == Silhouette::Card, |card| {
            card.child(
                div()
                    .w(px(CARD_BAR))
                    .h(theme::SPACE_4)
                    .rounded(theme::SPACE_2)
                    .bg(theme::FAN_EDGE),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(fan())
                    .child(fan())
                    .child(fan()),
            )
        });
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8 + theme::SPACE_2)
        .child(card.opacity(CARD_DIM))
        .child(
            Face::Small
                .apply(div(), cx)
                .text_color(label_ink(pal(cx)))
                .child(format!(
                    "No driver for this {}",
                    model::short_name(device.kind)
                )),
        )
}

/// Returns `device` as `shape` says, fans `fan` across, rows `row_width` wide and its ports
/// labelled as `labels` says, in a block of [`Shape::size`] that selects the device when
/// clicked.
fn device_block(
    screen: &Lights,
    (device, shape): (&Device, &Shape),
    (fan, row_width, labels): (f32, f32, Labels),
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let (width, height) = shape.size(fan, row_width, labels);
    let reach = reach(device.status());
    let content = match shape {
        Shape::Unset { .. } => unset(device, cx),
        Shape::NoDriver => no_driver(device, cx),
        Shape::Drawn { ports, .. } => {
            let mut fans = ports.iter().copied();
            let mut rows_of_fans = Vec::new();
            let mut rows = Vec::new();
            for (index, zone) in device.zones().iter().enumerate() {
                let at = (device, index, zone);
                match zone.topology() {
                    Topology::Fans { .. } => {
                        let count = fans.next().unwrap_or(0);
                        rows_of_fans.push(port(screen, at, (count, fan, labels), cx));
                    }
                    Topology::Strip(_) | Topology::Single => {
                        rows.push(row(screen, at, row_width, cx));
                    }
                }
            }
            let stack = (!rows_of_fans.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(labels.gap()))
                    .children(rows_of_fans)
            });
            let rows =
                (!rows.is_empty()).then(|| div().flex().flex_col().gap(px(ROW_GAP)).children(rows));
            div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(stack)
                .children(rows)
        }
    };
    div()
        .id(ElementId::NamedInteger(
            "stage-device".into(),
            u64::from(device.id().get()),
        ))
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

/// Returns the quiet button `id` that searches for devices again, under a page's empty state.
pub(crate) fn look_again(id: &'static str, cx: &Context<'_, Lights>) -> Button {
    button(
        id,
        "Look again",
        (Variant::Secondary, Height::Compact),
        None,
        cx,
    )
    .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.look_again(win, cx)))
}

/// Returns whether the empty stage's picture and the padding round it fit a stage `area`
/// across and tall; the text and button under it overlap its sparse foot.
fn empty_room((width, _): (f32, f32)) -> Room {
    if PADDING.mul_add(2., art::EMPTY_SIDE) <= width {
        Room::Fits
    } else {
        Room::Scrolls
    }
}

/// Returns the stage with no devices: the picture of a scan, the true status under it, and
/// the one action that looks again.
fn empty(link: &Link, cx: &Context<'_, Lights>) -> Div {
    let status = match link {
        Link::Samples | Link::Connected => "No supported device is connected".to_owned(),
        Link::Connecting => "Connecting to the lighting service\u{2026}".to_owned(),
        Link::Failed(why) => format!("The lighting service is not available: {why}"),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(img(art::empty()).size(px(art::EMPTY_SIDE)))
        .child(Face::Ui.apply(div(), cx).mt(-theme::SPACE_24).child(status))
        .child(div().mt(theme::GUTTER).child(look_again("look-again", cx)))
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
        Status::Ready | Status::Unsupported | Status::Faulted(_) => ("LED counts", pal(cx).text),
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
        .child(Face::Strong.apply(div(), cx).text_color(ink).child(heading))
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

/// Returns one device with the stage of `area` to itself, and whether it fits.
///
/// That is its LED count form while it is open, its drawing at the largest size that fits,
/// or, with a port of fans picked in the tree, that port's fans alone.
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
    let port = match screen.row {
        Row::Zone(id, index) if id == device.id() => {
            device
                .zones()
                .get(index)
                .and_then(|zone| match zone.topology() {
                    Topology::Fans { fans, .. } => Some((index, fans.get())),
                    Topology::Strip(_) | Topology::Single => None,
                })
        }
        Row::All | Row::Device(_) | Row::Zone(..) => None,
    };
    if let (Some((index, fans)), Some(zone)) =
        (port, port.and_then(|(at, _)| device.zones().get(at)))
    {
        let shape = Shape::Drawn {
            ports: vec![fans],
            rows: 0,
        };
        let arranged = fit::fit(area, std::slice::from_ref(&shape), Labels::Bare);
        let row = port_alone(screen, (device, index, zone), (fans, arranged.fan), cx);
        return (row, arranged.room);
    }
    let shape = fit::shape(device);
    let arranged = fit::fit(area, std::slice::from_ref(&shape), Labels::Named);
    let sizes = (arranged.fan, ROW_WIDTH.1, Labels::Named);
    (
        device_block(screen, (device, &shape), sizes, cx),
        arranged.room,
    )
}

/// Returns port `index` of `device` alone on the stage, its `fans` fans `fan` across.
fn port_alone(
    screen: &Lights,
    at: (&Device, usize, &Zone),
    (fans, fan): (usize, f32),
    cx: &Context<'_, Lights>,
) -> AnyElement {
    port(screen, at, (fans, fan, Labels::Bare), cx).into_any_element()
}

/// Returns every device in place as [`fit::fit`] arranges them on the stage of `area`, all at
/// one scale with their ports unnamed, and whether they fit.
///
/// The devices with fans go side by side, and the others at their side, in a row under them,
/// or in a column under them.
fn all(screen: &Lights, area: (f32, f32), cx: &Context<'_, Lights>) -> (AnyElement, Room) {
    let list = screen.model.read(cx);
    let shapes: Vec<Shape> = list.devices().iter().map(fit::shape).collect();
    let arranged = fit::fit(area, &shapes, Labels::Bare);
    let sizes = (arranged.fan, ROW_WIDTH.0, Labels::Bare);
    let (with_fans, without): (Vec<_>, Vec<_>) = list
        .devices()
        .iter()
        .zip(&shapes)
        .partition(|(_, shape)| shape.has_fans());
    let side = match arranged.others {
        Others::Row => div().flex().items_start(),
        Others::Absent | Others::Beside | Others::Column => div().flex().flex_col().items_start(),
    };
    let side = side.gap(px(OTHERS_GAP)).children(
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
        _ if list.devices().is_empty() => (
            empty(screen.service.link(), cx).into_any_element(),
            empty_room(area),
        ),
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

    /// Checks the empty stage at the minimum window with both panels open at their default
    /// widths: the picture and its padding fit, so nothing is cut unseen; a narrower stage says
    /// it scrolls.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_empty_picture_fits_the_smallest_stage() {
        let least = centre::body_in(
            theme::WINDOW_MIN,
            (theme::LEFT_DOCK.0, theme::RIGHT_DOCK.0 + 1.),
            0.,
        );
        assert_eq!(least.0, 492.);
        assert_eq!(empty_room(least), Room::Fits);
        assert_eq!(
            empty_room((PADDING.mul_add(2., art::EMPTY_SIDE) - 1., 634.)),
            Room::Scrolls
        );
    }

    /// Checks the zone label's colour on the stage: the dark stage palette's in a light theme,
    /// the theme's own in a dark one, told apart by Contrast, whose own is not Dark's.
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
        assert_eq!(label_ink(&crate::palette::LIGHT), grey(143.));
        assert_eq!(label_ink(&crate::palette::DARK), grey(143.));
        let contrast = crate::palette::built_in()
            .into_iter()
            .find(|theme| theme.name == "Contrast")
            .unwrap();
        assert_eq!(label_ink(&contrast.palette), grey(200.));
    }

    /// Checks which unsupported devices are drawn as hardware: only a graphics card, whose
    /// look the app knows; a hub or a board is its outline alone.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_a_card_is_drawn_as_a_card() {
        assert_eq!(silhouette(DeviceKind::Graphics), Silhouette::Card);
        assert_eq!(silhouette(DeviceKind::FanHub), Silhouette::Outline);
        assert_eq!(silhouette(DeviceKind::Motherboard), Silhouette::Outline);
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
