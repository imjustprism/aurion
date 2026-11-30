//! The live layer: every LED, live colour dot and effect preview, repainted alone on animation
//! frames.
//!
//! The workspace, [`Lights`], is a cached view: GPUI replays its last frame until its state
//! changes. Where it shows live colours it lays out a slot, an empty box that records where it
//! is, what clips it and how to paint it each time the workspace is drawn. The window's root,
//! [`Shell`], draws the workspace and over it one canvas that renders every device's effect at
//! the frame's time and paints each slot that can be seen. So an animation frame rebuilds the
//! root and that canvas, never the workspace, and asks for the next frame only while a slot in
//! view moves. Menus and tooltips are drawn after the root and stay on top.
//!
//! A block of the workspace drawn over a slot, such as a device dragged onto another on the
//! Layout page, records itself as a cover; a slot under a later cover is painted still by the
//! workspace itself, under the block, instead of live over it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aurion_core::{EffectKind, Millis};
use aurion_proto::DeviceList;
use gpui_kit::{
    App, AppContext as _, Bounds, Canvas, ContentMask, Context, Entity, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StyleRefinement, Styled as _, Task,
    TextAlign, Window, canvas, div,
};

use crate::app::{Lights, Motion, Page};
use crate::model;
use crate::palette::Theme;
use crate::render;
use crate::theme::Face;

/// The gap between frames when LED animation is reduced: 30 frames a second.
const REDUCED_FRAME: Duration = Duration::from_millis(33);

/// Paints a slot from the device model at a time into its bounds.
pub(crate) type Paint = Rc<dyn Fn(&DeviceList, Millis, Bounds<Pixels>, &mut Window)>;

/// Whether what a slot shows changes from one frame to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Change {
    /// It changes only when the model does.
    #[default]
    Still,
    /// It changes every frame.
    Moving,
}

impl Change {
    /// Returns how a preview of `effect` changes.
    pub(crate) fn of(effect: EffectKind) -> Self {
        if effect.animates() {
            Self::Moving
        } else {
            Self::Still
        }
    }
}

/// The order slots and covers were laid out in; a later one is drawn above an earlier one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Order(usize);

/// One place the workspace shows live colours.
struct Slot {
    /// When it was laid out.
    order: Order,
    /// Where it is in the window.
    bounds: Bounds<Pixels>,
    /// What clips it: the scroll area or canvas around it.
    clip: Bounds<Pixels>,
    /// Whether it changes every frame.
    change: Change,
    /// How it is painted.
    paint: Paint,
}

/// A block of the workspace drawn above the slots laid out before it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cover {
    /// When it was laid out.
    order: Order,
    /// Where it is in the window.
    bounds: Bounds<Pixels>,
}

/// The slots the workspace laid out when it was last drawn, and the frames the layer asks for.
pub(crate) struct Slots {
    /// The devices the slots paint.
    model: Entity<DeviceList>,
    /// Every slot, in layout order.
    each: Vec<Slot>,
    /// Every cover, in layout order.
    covers: Vec<Cover>,
    /// The order the next slot or cover gets.
    next: Order,
    /// Where the frame rate goes in the status bar.
    fps: Option<Bounds<Pixels>>,
    /// The time the layer last painted at, which a slot painted still shows.
    at: Millis,
    /// Whether the layer asked for another frame when it last painted: [`Change::Moving`]
    /// when it did.
    asked: Change,
    /// The pending frame while animation is reduced.
    timer: Option<Task<()>>,
}

impl Slots {
    /// Returns the order for the next slot or cover, and counts it.
    fn take_order(&mut self) -> Order {
        let order = self.next;
        self.next = Order(order.0.saturating_add(1));
        order
    }

    /// Returns whether the slot laid out `order` is under a cover laid out after it.
    fn covered(&self, order: Order, bounds: Bounds<Pixels>) -> bool {
        under(&self.covers, order, bounds)
    }
}

/// The slots, shared by the workspace that lays them out and the layer that paints them.
pub(crate) type Board = Rc<RefCell<Slots>>;

/// Returns an empty board for the slots that paint `model`.
pub(crate) fn board(model: Entity<DeviceList>) -> Board {
    Rc::new(RefCell::new(Slots {
        model,
        each: Vec::new(),
        covers: Vec::new(),
        next: Order::default(),
        fps: None,
        at: Millis(0),
        asked: Change::Still,
        timer: None,
    }))
}

/// Forgets every slot and cover, before the workspace lays them out again.
pub(crate) fn clear(board: &Board) {
    let mut slots = board.borrow_mut();
    slots.each.clear();
    slots.covers.clear();
    slots.next = Order::default();
    slots.fps = None;
}

/// Returns whether a slot laid out `order` at `bounds` is under one of `covers` laid out after
/// it.
fn under(covers: &[Cover], order: Order, bounds: Bounds<Pixels>) -> bool {
    covers
        .iter()
        .any(|cover| cover.order > order && cover.bounds.intersects(&bounds))
}

/// Returns the slots of `each` the layer paints: those that can be seen and are not covered.
fn shown<'a>(each: &'a [Slot], covers: &'a [Cover]) -> impl Iterator<Item = &'a Slot> {
    each.iter().filter(|slot| {
        slot.bounds.intersects(&slot.clip) && !under(covers, slot.order, slot.bounds)
    })
}

/// Returns whether any slot the layer paints changes every frame.
fn moving(each: &[Slot], covers: &[Cover]) -> bool {
    shown(each, covers).any(|slot| slot.change == Change::Moving)
}

/// Returns an empty box that records itself on `board` as a slot painted by `paint`; under a
/// cover it paints itself, still, with the workspace.
pub(crate) fn slot(board: &Board, change: Change, paint: Paint) -> Canvas<Order> {
    let laid = Rc::clone(board);
    let painted = Rc::clone(board);
    let still = Rc::clone(&paint);
    canvas(
        move |bounds, window, _| {
            let clip = window.content_mask().bounds;
            let mut slots = laid.borrow_mut();
            let order = slots.take_order();
            slots.each.push(Slot {
                order,
                bounds,
                clip,
                change,
                paint,
            });
            order
        },
        move |bounds, order, window, cx| {
            let slots = painted.borrow();
            if slots.covered(order, bounds) {
                still(slots.model.read(cx), slots.at, bounds, window);
            }
        },
    )
}

/// Returns an empty box that records its bounds on `board` as a cover; put it first in the
/// block it stands for, with the block's size.
pub(crate) fn cover(board: &Board) -> Canvas<()> {
    let board = Rc::clone(board);
    canvas(
        move |bounds, _, _| {
            let mut slots = board.borrow_mut();
            let order = slots.take_order();
            slots.covers.push(Cover { order, bounds });
        },
        |_, (), _, _| {},
    )
}

/// Returns an empty box that records where the frame rate goes.
pub(crate) fn fps_slot(board: &Board) -> Canvas<()> {
    let board = Rc::clone(board);
    canvas(
        move |bounds, _, _| board.borrow_mut().fps = Some(bounds),
        |_, (), _, _| {},
    )
}

/// Paints the slots of `board` the layer shows at `at`, each inside its clip, and returns
/// whether any of them moves.
fn paint_slots(board: &Board, at: Millis, window: &mut Window, cx: &App) -> Change {
    let slots = board.borrow();
    let list = slots.model.read(cx);
    for slot in shown(&slots.each, &slots.covers) {
        let mask = ContentMask { bounds: slot.clip };
        window.with_content_mask(Some(mask), |window| {
            (slot.paint)(list, at, slot.bounds, window);
        });
    }
    if moving(&slots.each, &slots.covers) {
        Change::Moving
    } else {
        Change::Still
    }
}

/// Paints `fps` frames a second at the right of `anchor`, in the data face.
fn paint_fps(fps: f32, anchor: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let text = SharedString::from(format!("{fps:.0} fps"));
    let (run, size) = Face::Data.run(text.len(), cx);
    let line = window.text_system().shape_line(text, size, &[run], None);
    line.paint(
        anchor.origin,
        anchor.size.height,
        TextAlign::Right,
        Some(anchor.size.width),
        window,
        cx,
    )
    .unwrap_or_default();
}

/// Asks for the next frame of the root view: at once, or after [`REDUCED_FRAME`] when
/// `motion` is reduced.
fn ask_frame(board: &Board, motion: Motion, window: &Window, cx: &App) {
    match motion {
        Motion::Full => window.request_animation_frame(),
        Motion::Reduced if board.borrow().timer.is_none() => {
            let view = window.current_view();
            let timer = cx.background_executor().timer(REDUCED_FRAME);
            let pending = Rc::clone(board);
            let task = cx.spawn(async move |app| {
                timer.await;
                pending.borrow_mut().timer = None;
                app.update(|app| app.notify(view));
            });
            board.borrow_mut().timer = Some(task);
        }
        Motion::Reduced => {}
    }
}

/// Paints the live layer over the window: the slots at `at`, the frame rate `fps` while they
/// move, and asks for the next frame while they do and the window can be seen.
fn paint_layer(
    board: &Board,
    (at, fps, motion): (Millis, Option<f32>, Motion),
    window: &mut Window,
    cx: &mut App,
) {
    let moves = paint_slots(board, at, window, cx);
    let asked = if window.is_visible() {
        moves
    } else {
        Change::Still
    };
    let anchor = {
        let mut slots = board.borrow_mut();
        slots.at = at;
        slots.asked = asked;
        slots.fps
    };
    if let (Change::Moving, Some(fps), Some(anchor)) = (asked, fps, anchor) {
        paint_fps(fps, anchor, window, cx);
    }
    if asked == Change::Moving {
        ask_frame(board, motion, window, cx);
    }
}

/// The frame rate while the layer animates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pace {
    /// When the last frame was drawn, as time since the effects' clock started.
    last: Option<Duration>,
    /// The frames a second, smoothed.
    fps: Option<f32>,
}

impl Pace {
    /// Returns the pace after a frame drawn at `now`; it starts over when the frame before did
    /// not ask for this one.
    fn next(self, now: Duration, asked: Change) -> Self {
        let fps = match asked {
            Change::Moving => {
                let gap = self.last.map(|last| now.saturating_sub(last));
                model::smoothed_fps(self.fps, gap)
            }
            Change::Still => None,
        };
        Self {
            last: Some(now),
            fps,
        }
    }
}

/// The window's root: the cached workspace, and the live layer over it.
pub(crate) struct Shell {
    /// The workspace.
    lights: Entity<Lights>,
    /// The devices, whose LED colours the layer renders.
    model: Entity<DeviceList>,
    /// The slots the workspace lays out.
    board: Board,
    /// When the effects' clock started, read from GPUI's clock.
    epoch: Instant,
    /// The frame rate while animating.
    pace: Pace,
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let now = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.epoch);
        let at = render::millis(now);
        self.model
            .update(cx, |list, _| render::render_all(list, at));
        self.pace = self.pace.next(now, self.board.borrow().asked);
        let shown = (at, self.pace.fps, self.lights.read(cx).motion);
        let board = Rc::clone(&self.board);
        let layer = canvas(
            |_, _, _| {},
            move |_, (), window, app| paint_layer(&board, shown, window, app),
        )
        .absolute()
        .inset_0();
        div()
            .relative()
            .size_full()
            .child(
                self.lights
                    .clone()
                    .cached(StyleRefinement::default().size_full()),
            )
            .child(layer)
    }
}

/// Returns the root view over a new workspace showing `page`, over the model of `list` with
/// `themes` on offer.
pub(crate) fn root(
    list: DeviceList,
    (themes, page): (Vec<Theme>, Page),
    window: &mut Window,
    cx: &mut App,
) -> Entity<Shell> {
    let model = cx.new(|_| list);
    let board = board(model.clone());
    let shared = (model.clone(), Rc::clone(&board));
    let lights = cx.new(|cx| {
        let mut lights = Lights::new(shared, themes, window, cx);
        lights.page = page;
        lights
    });
    cx.new(|cx| Shell {
        lights,
        model,
        board,
        epoch: cx.background_executor().now(),
        pace: Pace::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{point, px, size};

    /// Returns the 10 px square at `x`.
    fn square(x: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(0.)), size(px(10.), px(10.)))
    }

    /// Returns a slot laid out `order`, the 10 px square at `x` clipped to the 100 px square at
    /// the origin.
    fn at(order: usize, x: f32, change: Change) -> Slot {
        Slot {
            order: Order(order),
            bounds: square(x),
            clip: Bounds::new(point(px(0.), px(0.)), size(px(100.), px(100.))),
            change,
            paint: Rc::new(|_, _, _, _| {}),
        }
    }

    /// Checks when the layer asks for frames: a moving slot in view does; a moving slot
    /// scrolled out of its clip, or under a block drawn after it, does not; still slots and no
    /// slots never do.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn frames_only_for_moving_slots_in_view() {
        let still = at(0, 0., Change::Still);
        assert!(moving(&[still, at(1, 50., Change::Moving)], &[]));
        assert!(!moving(&[at(0, 150., Change::Moving)], &[]));
        assert!(!moving(
            &[at(0, 0., Change::Still), at(1, 50., Change::Still)],
            &[]
        ));
        assert!(!moving(&[], &[]));
        let above = Cover {
            order: Order(1),
            bounds: square(55.),
        };
        assert!(!moving(&[at(0, 50., Change::Moving)], &[above]));
        let below = Cover {
            order: Order(0),
            bounds: square(55.),
        };
        assert!(moving(&[at(1, 50., Change::Moving)], &[below]));
    }

    /// Checks the frame rate: it is measured only between frames the layer asked for, and
    /// starts over after a still frame.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_frame_rate_counts_only_asked_frames() {
        let ms = Duration::from_millis;
        let first = Pace::default().next(ms(1000), Change::Moving);
        assert_eq!(first.fps, None);
        let second = first.next(ms(1020), Change::Moving);
        assert!(second.fps.is_some_and(|fps| (fps - 50.).abs() < 0.01));
        assert_eq!(second.next(ms(1040), Change::Still).fps, None);
    }
}
