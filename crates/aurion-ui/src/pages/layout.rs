//! The Layout page: every device drawn on a canvas with a faint dot grid, where the user drags
//! it to where it sits. Positions are kept while the app runs.

use aurion_proto::{Device, DeviceKind, Status, Topology};
use gpui_kit::{
    AnyElement, App, Bounds, Context, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, Styled as _, Window, canvas, div, fill,
    point, px, size,
};

use crate::app::Lights;
use crate::kit::badge::{self, Dot, badge};
use crate::leds::{self, Shown};
use crate::palette::pal;
use crate::theme::{self, Face};
use crate::{colour, model};

/// The left edge where devices start on the canvas.
pub(crate) const FIRST_LEFT: Pixels = px(32.);
/// The top edge of the first device on the canvas.
pub(crate) const FIRST_TOP: Pixels = px(32.);
/// The distance between the tops of devices stacked at the start.
pub(crate) const SPACING: Pixels = px(170.);
/// The canvas's height.
const CANVAS_HEIGHT: Pixels = px(480.);
/// The spacing of the canvas's dots, from the "Canvas" mockup's 22 px grid.
const GRID: f32 = 22.;
/// A fan's size on the canvas.
const FAN: f32 = 32.;
/// The gap between fans on the canvas.
const FAN_GAP: f32 = 8.;

/// Paints a 2 px dot every [`GRID`] pixels across `bounds`.
fn paint_dots(bounds: Bounds<Pixels>, window: &mut Window) {
    let dot = colour::to_hsla(theme::LED_OFF);
    let columns = leds::whole(f32::from(bounds.size.width) / GRID);
    let rows = leds::whole(f32::from(bounds.size.height) / GRID);
    for row in 1..=rows {
        for column in 1..=columns {
            let at = bounds.origin
                + point(
                    px(GRID * leds::count_f32(column)),
                    px(GRID * leds::count_f32(row)),
                );
            window.paint_quad(
                fill(Bounds::centered_at(at, size(px(2.), px(2.))), dot).corner_radii(px(1.)),
            );
        }
    }
}

/// Returns the drawing of `device` on the canvas: its fans, strips or a placeholder.
fn drawing(screen: &Lights, device: &Device, cx: &App) -> AnyElement {
    match (device.kind, device.status()) {
        (DeviceKind::FanHub, status) => {
            let shown = if status == Status::Unsupported {
                Shown::Outline
            } else {
                Shown::Lit
            };
            let ports = device.zones().len();
            let width = (FAN + FAN_GAP).mul_add(leds::count_f32(ports), -FAN_GAP);
            let tall = FAN_GAP.mul_add(2., FAN * 3.);
            leds::painter(
                screen.model.clone(),
                device.id(),
                move |device, bounds, window| {
                    for (column, zone) in device.zones().iter().enumerate() {
                        for (slot, rings) in leds::fans(zone).enumerate() {
                            let x = (FAN + FAN_GAP).mul_add(leds::count_f32(column), FAN / 2.);
                            let y = (FAN + FAN_GAP).mul_add(leds::count_f32(slot), FAN / 2.);
                            leds::paint_fan(
                                bounds.origin + point(px(x), px(y)),
                                FAN,
                                rings,
                                shown,
                                window,
                            );
                        }
                    }
                },
            )
            .w(px(width))
            .h(px(tall))
            .into_any_element()
        }
        (_, Status::Ready) => leds::painter(
            screen.model.clone(),
            device.id(),
            |device, bounds, window| {
                let strips = device.zones().iter().filter(|zone| !zone.leds().is_empty());
                for (row, zone) in strips.enumerate() {
                    let y = 14_f32.mul_add(leds::count_f32(row), 6.);
                    let width = f32::from(bounds.size.width);
                    match zone.topology() {
                        Topology::Strip(_) | Topology::Fans { .. } => {
                            leds::paint_strip(
                                zone.leds(),
                                bounds.origin + point(px(0.), px(y)),
                                width,
                                Shown::Lit,
                                window,
                            );
                        }
                        Topology::Single => {
                            let bar = Bounds::new(
                                bounds.origin + point(px(0.), px(y - 3.)),
                                size(bounds.size.width, px(6.)),
                            );
                            leds::paint_bar(zone.leds().first().copied(), bar, window);
                        }
                    }
                }
            },
        )
        .w(px(160.))
        .h(px(48.))
        .into_any_element(),
        (_, Status::NeedsSetup | Status::Unsupported) => div()
            .w(px(160.))
            .children(
                badge::for_status(device.status())
                    .map(|(kind, words)| badge(kind, words, Dot::Hidden, cx)),
            )
            .into_any_element(),
    }
}

/// Returns the block of `device` at `at` on the canvas: its drawing over its name.
fn block(
    screen: &Lights,
    device: &Device,
    at: Point<Pixels>,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let id = device.id();
    div()
        .id(ElementId::NamedInteger(
            "layout-device".into(),
            u64::from(id.get()),
        ))
        .absolute()
        .left(at.x)
        .top(at.y)
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .p(theme::SPACE_12)
        .rounded(theme::RADIUS_POPOVER)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .bg(pal(cx).panel)
        .cursor_grab()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.start_drag(id, event.position, cx);
                cx.stop_propagation();
            }),
        )
        .child(drawing(screen, device, cx))
        .child(
            Face::Small
                .apply(div(), cx)
                .child(model::friendly_name(device)),
        )
        .into_any_element()
}

/// Returns the canvas: the dot grid, then each device at its position.
fn board(screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    let list = screen.model.read(cx);
    let below = list
        .devices()
        .iter()
        .filter(|device| Some(device.id()) != screen.top);
    let above = list
        .devices()
        .iter()
        .filter(|device| Some(device.id()) == screen.top);
    let blocks = below.chain(above).map(|device| {
        let at = screen
            .positions
            .get(&device.id())
            .copied()
            .unwrap_or(point(FIRST_LEFT, FIRST_TOP));
        block(screen, device, at, cx)
    });
    div()
        .id("layout-canvas")
        .relative()
        .w_full()
        .h(CANVAS_HEIGHT)
        .overflow_hidden()
        .rounded(theme::RADIUS_POPOVER)
        .bg(pal(cx).stage)
        .child(
            canvas(
                |_, _, _| {},
                |bounds, (), window, _| paint_dots(bounds, window),
            )
            .absolute()
            .size_full(),
        )
        .children(blocks)
}

/// Returns the Layout tab: the canvas with the devices, and what positions do today.
pub(crate) fn doc(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .p(theme::SPACE_12)
        .child(board(screen, cx))
        .child(
            Face::Small
                .apply(div(), cx)
                .child("Drag each device to where it sits in your case."),
        )
        .into_any_element()
}
