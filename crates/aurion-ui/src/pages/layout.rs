//! The Layout page: every device drawn live at its place in the layout space, over a faint dot
//! grid, where the user drags it to where it sits.
//!
//! Each device is drawn from `aurion_core::layout`, the same geometry the whole-layout effects
//! read, so what the page shows is what the effect runs across. The model keeps every place
//! inside the space. The canvas fills the page card; the space is scaled to fit it, keeping its
//! shape, and centred, and the devices scale with it.

use aurion_core::layout::{self, Lane, Lanes, ROW_HEIGHT, ROW_WIDTH, RoomSize};
use aurion_core::{FanIndex, Rgb8, Ring, RoomPoint, RunAcross};
use aurion_proto::{Command, Device, Status, Zone};
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    Styled as _, Window, canvas, div, fill, point, px, size,
};

use crate::app::Lights;
use crate::kit::badge::{self, badge};
use crate::kit::button::{Height, Variant, button};
use crate::kit::empty::empty_state;
use crate::leds::{self, Shown};
use crate::model::{self, Shared};
use crate::pages::states::look_again;
use crate::palette::{on_stage, pal};
use crate::setup::{self, SetupForm};
use crate::theme::{self, Face};
use crate::{centre, colour, live};

/// The least margin between the canvas's edge and the layout space.
const MARGIN: f32 = 16.;
/// The room under the layout space for the name of a device at its bottom edge.
const NAME_ROOM: f32 = 36.;
/// The spacing of the canvas's dots, from the "Canvas" mockup's 22 px grid, at scale 1.
const GRID: f32 = 22.;
/// The largest strip dot on the canvas, at scale 1.
const DOT: f32 = 6.;
/// The height of a bar standing for a single light or an uncounted strip, at scale 1.
const BAR: f32 = 6.;
/// The padding around the canvas, and the room under it for the line saying what to do: an
/// 8 px gap and up to two 16 px lines.
const AROUND: (f32, f32) = (12., 8. + 2. * 16.);
/// The smallest the layout space is drawn, so a device never shrinks past reading.
const MIN_SCALE: f32 = 0.5;

/// How the layout space sits on the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    /// The canvas's width and height, in pixels.
    pub(crate) canvas: (f32, f32),
    /// Pixels per layout unit.
    pub(crate) scale: f32,
    /// Where the space's top-left corner sits on the canvas, in pixels.
    pub(crate) origin: (f32, f32),
    /// The layout space it fits, in layout units.
    space: RoomSize,
}

impl Fit {
    /// Returns layout units `value` as pixels at this scale.
    fn px(self, value: i32) -> f32 {
        pixels(value) * self.scale
    }

    /// Returns where layout point `at` sits on the canvas, in pixels.
    fn at(self, at: RoomPoint) -> (f32, f32) {
        (self.origin.0 + self.px(at.x), self.origin.1 + self.px(at.y))
    }
}

/// Returns how the layout space `space` sits on a page card `body` pixels in size.
///
/// The canvas fills the body less its padding and the line under it; the space is scaled,
/// keeping its shape, to the largest that leaves [`MARGIN`] round it and [`NAME_ROOM`] under
/// it, never under [`MIN_SCALE`], and centred.
pub(crate) fn fit(body: (f32, f32), space: RoomSize) -> Fit {
    let (pad, under) = AROUND;
    let canvas = (
        pad.mul_add(-2., body.0).max(0.),
        pad.mul_add(-2., body.1 - under).max(0.),
    );
    let (width, height) = (pixels(space.width()), pixels(space.height()));
    let scale = (MARGIN.mul_add(-2., canvas.0) / width)
        .min((MARGIN.mul_add(-2., canvas.1) - NAME_ROOM) / height)
        .max(MIN_SCALE);
    let origin = (
        (width.mul_add(-scale, canvas.0) / 2.).max(MARGIN),
        ((canvas.1 - height.mul_add(scale, NAME_ROOM)) / 2.).max(MARGIN),
    );
    Fit {
        canvas,
        scale,
        origin,
        space,
    }
}

/// Returns the whole layout units nearest `distance` pixels at scale 1.
pub(crate) fn units(distance: Pixels) -> i32 {
    let target = f64::from(f32::from(distance));
    let (mut low, mut high) = (-65_536_i32, 65_536_i32);
    while low < high {
        let middle = low + (high - low) / 2;
        if f64::from(middle) + 0.5 >= target {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

/// Returns `value` layout units as pixels.
fn pixels(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(i16::MAX))
}

/// Paints a 2 px dot every `grid` pixels across `bounds`, the layout space, corners included.
fn paint_dots(bounds: Bounds<Pixels>, grid: f32, window: &mut Window) {
    let dot = colour::to_hsla(theme::LED_OFF);
    let columns = leds::whole(f32::from(bounds.size.width) / grid);
    let rows = leds::whole(f32::from(bounds.size.height) / grid);
    for row in 0..=rows {
        for column in 0..=columns {
            let at = bounds.origin
                + point(
                    px(grid * leds::count_f32(column)),
                    px(grid * leds::count_f32(row)),
                );
            window.paint_quad(
                fill(Bounds::centered_at(at, size(px(2.), px(2.))), dot).corner_radii(px(1.)),
            );
        }
    }
}

/// Paints zone `zone` in lane `lane` of a box whose top-left is `origin`, at `scale` pixels a
/// unit, every LED where `aurion_core::layout` puts it.
///
/// Fans are drawn as fans, a strip's LEDs where they sit (a long strip averaged into cells at
/// least [`leds::MIN_CELL`] across), a single light as a bar, and a strip whose count is not
/// set as an outlined bar.
fn paint_zone(
    (origin, scale): (Point<Pixels>, f32),
    (zone, lane): (&Zone, Lane),
    shown: Shown,
    window: &mut Window,
) {
    let scaled = |value: i32| pixels(value) * scale;
    let at = |offset: RoomPoint| origin + point(px(scaled(offset.x)), px(scaled(offset.y)));
    let lit = |led: Option<Rgb8>| match shown {
        Shown::Lit => led,
        Shown::Outline => None,
    };
    let bar = |top: i32| {
        let middle = at(RoomPoint::new(0, top.saturating_add(ROW_HEIGHT / 2)));
        Bounds::new(
            middle - point(px(0.), px(BAR * scale / 2.)),
            size(px(scaled(ROW_WIDTH)), px(BAR * scale)),
        )
    };
    match lane {
        Lane::Fans { fans, .. } => {
            let fan = scaled(layout::FAN);
            for index in (0..fans.get()).filter_map(|index| u8::try_from(index).ok()) {
                if let Some(centre) = lane.fan_centre(FanIndex(index)) {
                    leds::paint_fan_body(at(centre), fan, window);
                }
            }
            for ((place, offset), led) in lane.leds().zip(zone.leds()) {
                let dot = match place.ring {
                    Ring::Inner => leds::INNER_DOT,
                    Ring::Outer | Ring::Run => leds::OUTER_DOT,
                };
                leds::paint_led(at(offset), fan * dot, lit(Some(*led)), window);
            }
        }
        Lane::Strip { top, .. } if zone.leds().is_empty() => {
            leds::paint_bar(None, bar(top), window);
        }
        Lane::Strip { .. } => paint_cells(
            (zone.leds(), lane),
            (at, scaled(ROW_WIDTH), scale),
            shown,
            window,
        ),
        Lane::Single { top } => {
            leds::paint_bar(lit(zone.leds().first().copied()), bar(top), window);
        }
    }
}

/// Paints a strip's `leds` in `lane` as [`leds::strip_cells`] cells across `width` pixels,
/// each in the average colour of its LEDs, centred between its first and last LED's place.
fn paint_cells(
    (leds_of, lane): (&[Rgb8], Lane),
    (at, width, scale): (impl Fn(RoomPoint) -> Point<Pixels>, f32, f32),
    shown: Shown,
    window: &mut Window,
) {
    let count = leds_of.len();
    let cells = leds::strip_cells(count, width);
    let dot = (width / leds::count_f32(cells.max(1))).min(DOT * scale);
    let mut places = lane.leds();
    for cell in 0..cells {
        let span = leds::cell_span(cell, cells, count);
        let mut ends = places.by_ref().take(span.len()).map(|(_, offset)| offset);
        let Some(first) = ends.next() else {
            return;
        };
        let last = ends.last().unwrap_or(first);
        let centre = midpoint(at(first), at(last));
        let led = match shown {
            Shown::Lit => leds_of.get(span).map(leds::average),
            Shown::Outline => None,
        };
        leds::paint_led(centre, dot, led, window);
    }
}

/// Returns the point half way between `from` and `to`.
fn midpoint(from: Point<Pixels>, to: Point<Pixels>) -> Point<Pixels> {
    point((from.x + to.x) / 2., (from.y + to.y) / 2.)
}

/// Returns the live drawing of `device`, its box's size at `scale`, reading the newest colours
/// each frame.
fn drawing(screen: &Lights, device: &Device, scale: f32) -> AnyElement {
    let shown = match device.status() {
        Status::Ready => Shown::Lit,
        Status::Unsupported | Status::NeedsSetup | Status::Faulted(_) => Shown::Outline,
    };
    let footprint = device.footprint();
    leds::painter(&screen.live, device, move |device, bounds, window, _| {
        let mut lanes = Lanes::new(device.zones().iter().map(Zone::topology));
        for zone in device.zones() {
            let lane = lanes.next_lane(zone.topology());
            paint_zone((bounds.origin, scale), (zone, lane), shown, window);
        }
    })
    .w(px(pixels(footprint.width()) * scale))
    .h(px(pixels(footprint.height()) * scale))
    .into_any_element()
}

/// Returns the block of `device` at its place on the canvas as `fit` places the space: its
/// drawing over its name, and why it does not light when it does not.
///
/// The block is as wide as the drawing, so it never reaches past the box the layout keeps
/// clear; a name and badge wider than that wrap under each other instead.
fn block(screen: &Lights, device: &Device, fit: Fit, cx: &Context<'_, Lights>) -> AnyElement {
    let id = device.id();
    let (left, top) = fit.at(device.place().unwrap_or_default());
    let width = px(pixels(device.footprint().width()) * fit.scale) + theme::SPACE_12 * 2.;
    let why = badge::for_status(device.status()).map(|(kind, words)| badge(kind, words, cx));
    div()
        .id(ElementId::NamedInteger(
            "layout-device".into(),
            u64::from(id.get()),
        ))
        .absolute()
        .left(px(left) - theme::SPACE_12)
        .top(px(top) - theme::SPACE_12)
        .w(width)
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .p(theme::SPACE_12)
        .rounded(theme::RADIUS_CARD)
        .border(theme::HAIRLINE)
        .border_color(if screen.top == Some(id) {
            pal(cx).border_strong
        } else {
            pal(cx).border
        })
        .bg(pal(cx).panel)
        .cursor_grab()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, win, cx| {
                this.start_drag(id, event.position, cx);
                win.focus(&this.focus.canvas, cx);
                cx.stop_propagation();
            }),
        )
        .child(live::cover(&screen.live).absolute().inset_0())
        .child(drawing(screen, device, fit.scale))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme::SPACE_8)
                .child(
                    Face::Small
                        .apply(div(), cx)
                        .min_w_0()
                        .child(model::friendly_name(device)),
                )
                .children(why),
        )
        .into_any_element()
}

/// Returns the canvas as `fit` sizes it: the dot grid over the layout space, then each device
/// at its place, the last dragged on top.
fn board(screen: &Lights, fit: Fit, cx: &Context<'_, Lights>) -> impl IntoElement {
    let list = screen.model.read(cx);
    let below = list
        .devices()
        .iter()
        .filter(|device| Some(device.id()) != screen.top);
    let above = list
        .devices()
        .iter()
        .filter(|device| Some(device.id()) == screen.top);
    let blocks = below
        .chain(above)
        .map(|device| block(screen, device, fit, cx));
    let space = size(
        px(fit.px(fit.space.width())),
        px(fit.px(fit.space.height())),
    );
    let corner = point(px(fit.origin.0), px(fit.origin.1));
    div()
        .id("layout-canvas")
        .track_focus(&screen.focus.canvas)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            this.on_canvas_key(event, cx);
        }))
        .relative()
        .flex_shrink_0()
        .w(px(fit.canvas.0))
        .h(px(fit.canvas.1))
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let area = Bounds::new(bounds.origin + corner, space);
                    paint_dots(area, GRID * fit.scale, window);
                },
            )
            .absolute()
            .size_full(),
        )
        .children(blocks)
}

/// Returns the line under the canvas: what to do, and what the lights show while dragging.
fn caption(screen: &Lights, cx: &Context<'_, Lights>) -> String {
    let all = model::together(screen.model.read(cx));
    let effect = match (all.effect, all.run) {
        (Shared::Same(effect), Shared::Same(RunAcross::WholeLayout)) if effect.spatial() => {
            format!(" {} runs across the whole layout.", effect.name())
        }
        (Shared::Same(effect), _) if effect.spatial() => {
            format!(" {} runs along each device.", effect.name())
        }
        (Shared::Same(_) | Shared::Mixed | Shared::None, _) => String::new(),
    };
    let list = screen.model.read(cx);
    let crowded: Vec<String> = list
        .crowded()
        .iter()
        .filter_map(|id| list.get(*id).map(model::friendly_name))
        .collect();
    let room = if crowded.is_empty() {
        String::new()
    } else {
        format!(
            " No free room was left for the {}; move it off the device it covers.",
            crowded.join(" and the ")
        )
    };
    format!("Drag each device to where it sits; the arrows nudge the one picked.{effect}{room}")
}

/// What the line under the canvas says.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Footer {
    /// What to do and how the effect runs across the layout.
    Caption(String),
    /// The last change refused, which the user would not otherwise see.
    Refused(String),
}

/// Returns what the line under the canvas says: a refusal while one is unanswered, else
/// `caption`.
fn footer(caption: String, refused: Option<String>) -> Footer {
    refused.map_or(Footer::Caption(caption), Footer::Refused)
}

/// Returns the line under the canvas for `said`, a refusal in red.
fn footer_line(said: Footer, cx: &Context<'_, Lights>) -> gpui_kit::Div {
    let line = Face::Small.apply(div(), cx).flex_1().min_w_0();
    match said {
        Footer::Caption(text) => line.child(text),
        Footer::Refused(text) => line.text_color(pal(cx).red).child(text),
    }
}

/// Returns the Layout page: the canvas, which the page card's dark surface is, with the
/// devices live, and a quiet footer on the same surface; everything on it is built with the
/// stage palette.
pub(crate) fn doc(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> AnyElement {
    on_stage(cx, || surface(screen, window, cx))
}

/// Returns what [`doc`] shows, built on the stage palette.
fn surface(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> AnyElement {
    if screen.model.read(cx).devices().is_empty() {
        return div()
            .p(theme::SPACE_24)
            .child(empty_state(
                "No devices to place yet.",
                Some(look_again("layout-look-again", cx)),
                cx,
            ))
            .into_any_element();
    }
    let fit = fit(centre::body(screen, window), screen.model.read(cx).space());
    let form = (|| {
        let id = screen.top?;
        let open = screen.setup.as_ref().filter(|form| form.device() == id)?;
        let block = div()
            .absolute()
            .top(theme::SPACE_12)
            .right(theme::SPACE_12)
            .flex()
            .flex_col()
            .gap(theme::SPACE_12)
            .p(theme::SPACE_12 + theme::SPACE_4)
            .rounded(theme::RADIUS_CARD)
            .border(theme::HAIRLINE)
            .border_color(pal(cx).border)
            .bg(pal(cx).panel)
            .occlude()
            .child(live::cover(&screen.live).absolute().inset_0())
            .child(Face::Small.apply(div(), cx).child(setup::WHAT_TO_COUNT))
            .child(setup::form(
                (open, screen.model.read(cx)),
                Variant::Primary,
                window,
                cx,
            ));
        Some(block)
    })();
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .p(px(AROUND.0))
        .child(
            div()
                .relative()
                .child(board(screen, fit, cx))
                .children(form),
        )
        .child(
            div()
                .flex()
                .items_start()
                .gap(theme::SPACE_12)
                .w(px(fit.canvas.0))
                .child(footer_line(
                    footer(caption(screen, cx), centre::refusal_words(screen, cx)),
                    cx,
                ))
                .children(counts_button(screen, cx))
                .child(
                    button(
                        "reset-layout",
                        "Reset layout",
                        (Variant::Ghost, Height::Compact),
                        Some(IconName::RotateCcw),
                        cx,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.reset_layout(cx))),
                ),
        )
        .into_any_element()
}

/// Returns the button that opens, or closes again, the LED count form of the device picked
/// on the canvas, while it has strips and Aurion drives it.
fn counts_button(screen: &Lights, cx: &Context<'_, Lights>) -> Option<Button> {
    let id = screen.top?;
    let device = screen.model.read(cx).get(id)?;
    let drivable = !matches!(device.status(), Status::Unsupported);
    (drivable && model::has_strips(device)).then(|| {
        button(
            "layout-counts",
            "Set LED counts",
            (Variant::Secondary, Height::Compact),
            None,
            cx,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
            let open = this.setup.as_ref().is_some_and(|form| form.device() == id);
            this.setup = if open {
                None
            } else {
                Some(SetupForm::new(this, id, win, cx))
            };
            cx.notify();
        }))
    })
}

/// Returns how far the arrow `keystroke` presses moves a device, in layout units: one, or ten
/// with Shift.
fn nudge(keystroke: &Keystroke) -> Option<(i32, i32)> {
    let step = if keystroke.modifiers.shift { 10 } else { 1 };
    match keystroke.key.as_str() {
        "left" => Some((-step, 0)),
        "right" => Some((step, 0)),
        "up" => Some((0, -step)),
        "down" => Some((0, step)),
        _ => None,
    }
}

impl Lights {
    /// Moves the device picked on the canvas with the arrow keys.
    fn on_canvas_key(&mut self, event: &KeyDownEvent, cx: &mut Context<'_, Self>) {
        let keystroke = &event.keystroke;
        let (Some(device), Some((dx, dy))) = (self.top, nudge(keystroke)) else {
            return;
        };
        let Some(from) = self.model.read(cx).get(device).and_then(Device::place) else {
            return;
        };
        let at = RoomPoint::new(from.x.saturating_add(dx), from.y.saturating_add(dy));
        self.refusal = self
            .apply(&Command::SetLayoutPosition { device, at }, cx)
            .err();
        cx.stop_propagation();
    }

    /// Places every device afresh.
    fn reset_layout(&mut self, cx: &mut Context<'_, Self>) {
        self.refusal = self.apply(&Command::ResetLayout, cx).err();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the line under the canvas: a refusal while one is unanswered, over what to do.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_refusal_shows_under_the_canvas() {
        let refused = Some("Not changed: the hub is gone.".to_owned());
        assert_eq!(
            footer("Drag a device.".to_owned(), refused),
            Footer::Refused("Not changed: the hub is gone.".to_owned())
        );
        assert_eq!(
            footer("Drag a device.".to_owned(), None),
            Footer::Caption("Drag a device.".to_owned())
        );
    }

    /// Checks how the space fits the page card.
    ///
    /// A 642 x 646 card fits by width, centred down; a wide body
    /// fits by height, centred across; a tiny one stops at the smallest scale; and a space
    /// grown to 632 units tall fits by height.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_space_fills_the_tab_keeping_its_shape() {
        let close = |got: f32, want: f32| (got - want).abs() < 1e-3;
        let window = fit((642., 646.), layout::SPACE);
        assert_eq!(window.canvas, (618., 582.));
        assert!(close(window.scale, 586. / 560.));
        assert!(close(window.origin.0, 16.));
        assert!(close(window.origin.1, 63.714_29));
        let wide = fit((1400., 646.), layout::SPACE);
        assert!(close(wide.scale, 1.285));
        assert!(close(wide.origin.0, 328.2));
        assert!(close(wide.origin.1, 16.));
        let tiny = fit((100., 100.), layout::SPACE);
        assert!(close(tiny.scale, MIN_SCALE));
        assert_eq!(tiny.origin, (MARGIN, MARGIN));
        let tall = fit((642., 646.), RoomSize::new(560, 632).unwrap());
        assert!(close(tall.scale, 514. / 632.));
        assert!(close(tall.origin.0, 81.278_5));
        assert!(close(tall.origin.1, 16.));
    }

    /// Checks the arrow keys: each moves one unit its way, ten with Shift, and other keys none.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn arrows_nudge_by_one_or_ten() {
        let key = |written: &'static str| nudge(&Keystroke::parse(written).unwrap());
        assert_eq!(key("left"), Some((-1, 0)));
        assert_eq!(key("down"), Some((0, 1)));
        assert_eq!(key("shift-up"), Some((0, -10)));
        assert_eq!(key("shift-right"), Some((10, 0)));
        assert_eq!(key("a"), None);
    }

    /// Checks that a drag distance becomes the nearest whole units, either way.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn drags_become_whole_units() {
        assert_eq!(units(px(0.)), 0);
        assert_eq!(units(px(12.4)), 12);
        assert_eq!(units(px(12.6)), 13);
        assert_eq!(units(px(-7.6)), -8);
        assert_eq!(units(px(1e9)), 65_536);
    }
}
