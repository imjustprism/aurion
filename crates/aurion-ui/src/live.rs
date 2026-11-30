//! The live layer: every LED, live colour dot and effect preview, repainted alone on animation
//! frames.
//!
//! The workspace, [`Lights`], is a cached view: GPUI replays its last frame until its state
//! changes. Where it shows live colours it lays out a slot, an empty box that records where it
//! is, what clips it, which device it reads and how to paint it each time the workspace is
//! drawn. The window's root, [`Shell`], draws the workspace and over it one canvas that renders
//! the effects of the devices the slots read, and only those, at the frame's time and paints
//! each slot that can be seen. So an animation frame rebuilds the
//! root and that canvas, never the workspace, and asks for the next frame only while a slot in
//! view moves. Menus and tooltips are drawn after the root and stay on top.
//!
//! A block of the workspace drawn over a slot, such as a device dragged onto another on the
//! Layout page, records itself as a cover; a slot under a later cover is painted still by the
//! workspace itself, under the block, instead of live over it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aurion_core::{EffectKind, Lighting, Millis};
use aurion_engine::render::{self, Renderer};
use aurion_proto::{DeviceId, DeviceList};
use gpui_kit::{
    App, AppContext as _, Bounds, Canvas, ContentMask, Context, Entity, EntityId, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StyleRefinement, Styled as _, TextAlign,
    Window, WindowId, canvas, div,
};

use crate::app::{Boot, Fps, Lights, Motion, Start};
use crate::pace::{self, Pacer, Rate, Run};
use crate::palette::on_stage;
use crate::theme::Face;

/// Paints a slot from the device model at a time into its bounds.
pub(crate) type Paint = Rc<dyn Fn(&DeviceList, Millis, Bounds<Pixels>, &mut Window, &App)>;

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
    /// The device whose LED colours it paints, if any.
    reads: Option<DeviceId>,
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
    /// Where the frame rate goes in the page header, with `--fps`.
    fps: Option<Bounds<Pixels>>,
    /// The time the layer last painted at, which a slot painted still shows.
    at: Millis,
    /// Whether the layer asked for another frame when it last painted: [`Change::Moving`]
    /// when it did.
    asked: Change,
    /// The frames asked for and when the next is due.
    frames: Frames,
    /// Renders the devices the slots read, keeping their spots between frames.
    renderer: Renderer,
    /// The devices the slots read this frame, sorted, each once; kept so a frame allocates
    /// nothing.
    reads: Vec<DeviceId>,
}

/// The views waiting for an animation frame, and when the next is due.
#[derive(Debug, Default)]
struct Frames {
    /// Decides at each display tick whether a frame is due.
    pacer: Pacer,
    /// The views to notify when it is, each once.
    waiting: Vec<EntityId>,
    /// The smallest gap any of them asked for since the last frame.
    gap: Option<Duration>,
    /// The windows a chain of display ticks runs in, each once.
    ticking: Chains,
    /// The first tick, which the pacer's times count from.
    epoch: Option<Instant>,
}

/// The windows a chain of display ticks runs in.
///
/// Each window runs its own chain, so a window that closes or is minimised, whose waiting
/// tick GPUI drops or stops calling, never stalls the frames another window asks for. A
/// closed window's entry stays; window ids are never reused, so it only costs its place.
#[derive(Debug, Default)]
struct Chains(Vec<WindowId>);

impl Chains {
    /// Returns whether a chain is to start in `window`: none runs there yet. Records it.
    fn start(&mut self, window: WindowId) -> bool {
        if self.0.contains(&window) {
            return false;
        }
        self.0.push(window);
        true
    }

    /// Records that the chain in `window` stopped.
    fn end(&mut self, window: WindowId) {
        self.0.retain(|running| *running != window);
    }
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
        frames: Frames::default(),
        renderer: Renderer::default(),
        reads: Vec::new(),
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

/// Returns an empty box that records itself on `board` as a slot painted by `paint`, reading
/// device `reads` when it shows one; under a cover it paints itself, still, with the workspace.
pub(crate) fn slot(
    board: &Board,
    (change, reads): (Change, Option<DeviceId>),
    paint: Paint,
) -> Canvas<Order> {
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
                reads,
                paint,
            });
            order
        },
        move |bounds, order, window, cx| {
            let slots = painted.borrow();
            let app: &App = cx;
            if slots.covered(order, bounds) {
                still(slots.model.read(app), slots.at, bounds, window, app);
            }
        },
    )
}

/// Returns a slot on `board` that paints a preview of `lighting` away from any device with
/// `paint`, moving while its effect does.
pub(crate) fn preview_slot(
    board: &Board,
    lighting: Lighting,
    paint: impl Fn(&Lighting, Millis, Bounds<Pixels>, &mut Window) + 'static,
) -> Canvas<Order> {
    slot(
        board,
        (Change::of(lighting.effect), None),
        Rc::new(move |_, at, bounds, window, _| paint(&lighting, at, bounds, window)),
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

/// Renders the devices the slots of `board` read at time `at` into their LED colours, each
/// once, and no other.
fn render_read(board: &Board, at: Millis, cx: &mut App) {
    let model = {
        let mut slots = board.borrow_mut();
        let slots = &mut *slots;
        slots.reads.clear();
        slots
            .reads
            .extend(slots.each.iter().filter_map(|slot| slot.reads));
        slots.reads.sort_unstable();
        slots.reads.dedup();
        slots.model.clone()
    };
    let mut slots = board.borrow_mut();
    let slots = &mut *slots;
    model.update(cx, |list, _| slots.renderer.render(list, at, &slots.reads));
}

/// Paints the slots of `board` the layer shows at `at`, each inside its clip, and returns
/// whether any of them moves.
fn paint_slots(board: &Board, at: Millis, window: &mut Window, cx: &App) -> Change {
    let slots = board.borrow();
    let list = slots.model.read(cx);
    for slot in shown(&slots.each, &slots.covers) {
        let mask = ContentMask { bounds: slot.clip };
        window.with_content_mask(Some(mask), |window| {
            (slot.paint)(list, at, slot.bounds, window, cx);
        });
    }
    if moving(&slots.each, &slots.covers) {
        Change::Moving
    } else {
        Change::Still
    }
}

/// Paints the frame rate `text` at the right of `anchor`, in the small face of the stage
/// palette, as the header it sits in is on the stage colour.
fn paint_fps(text: SharedString, anchor: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let (run, size) = on_stage(cx, || Face::Small.run(text.len(), cx));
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

/// Asks for an animation frame of the view being drawn, at most one every `gap`: the views
/// that asked are notified at the first display tick a frame is due.
pub(crate) fn ask_frame(board: &Board, gap: Duration, window: &Window) {
    let view = window.current_view();
    let start = {
        let mut slots = board.borrow_mut();
        let frames = &mut slots.frames;
        if !frames.waiting.contains(&view) {
            frames.waiting.push(view);
        }
        frames.gap = Some(frames.gap.map_or(gap, |asked| asked.min(gap)));
        frames.ticking.start(window.window_handle().window_id())
    };
    if start {
        tick(Rc::clone(board), window);
    }
}

/// Waits for the next display tick, then notifies the waiting views when a frame is due, or
/// waits for the tick after.
fn tick(board: Board, window: &Window) {
    window.on_next_frame(move |window, cx| {
        let due = {
            let mut slots = board.borrow_mut();
            let now = cx.background_executor().now();
            let frames = &mut slots.frames;
            let gap = frames.gap.unwrap_or(pace::FULL);
            let since = now.saturating_duration_since(*frames.epoch.get_or_insert(now));
            frames.pacer.due(since, gap)
        };
        if !due {
            tick(board, window);
            return;
        }
        let waiting = {
            let mut slots = board.borrow_mut();
            let frames = &mut slots.frames;
            frames.ticking.end(window.window_handle().window_id());
            frames.gap = None;
            frames.waiting.len()
        };
        for index in 0..waiting {
            let view = board.borrow().frames.waiting.get(index).copied();
            if let Some(view) = view {
                cx.notify(view);
            }
        }
        board.borrow_mut().frames.waiting.clear();
    });
}

/// Paints the live layer over the window: the slots at `at`, the frame rate `fps` while they
/// move, and asks for the next frame while they do and the window can be seen.
fn paint_layer(
    board: &Board,
    (at, fps, motion): (Millis, Option<SharedString>, Motion),
    window: &mut Window,
    cx: &mut App,
) {
    render_read(board, at, cx);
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
        let gap = match motion {
            Motion::Full => pace::FULL,
            Motion::Reduced => pace::REDUCED,
        };
        ask_frame(board, gap, window);
    }
}

/// The frame rate's text in the page header, rebuilt only when the number changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RateText {
    /// The frames a second it says.
    per_second: u32,
    /// What it says, such as `60 fps`.
    text: SharedString,
}

impl RateText {
    /// Returns the text for `per_second` frames a second, reusing this one when it says that.
    fn of(self, per_second: u32) -> Self {
        if self.per_second == per_second && !self.text.is_empty() {
            return self;
        }
        Self {
            per_second,
            text: SharedString::from(format!("{per_second} fps")),
        }
    }
}

/// The window's root: the cached workspace, and the live layer over it.
pub(crate) struct Shell {
    /// The workspace.
    lights: Entity<Lights>,
    /// The slots the workspace lays out.
    board: Board,
    /// When the effects' clock started, read from GPUI's clock.
    epoch: Instant,
    /// The frame rate while animating, worked out only with `--fps`.
    rate: Rate,
    /// The frame rate's text.
    rate_text: RateText,
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let now = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.epoch);
        let at = render::millis(now);
        let run = match self.board.borrow().asked {
            Change::Moving => Run::Continues,
            Change::Still => Run::Starts,
        };
        let fps = match self.lights.read(cx).fps {
            Fps::Shown => {
                self.rate = self.rate.next(now, run);
                self.rate.per_second().map(|per_second| {
                    self.rate_text = std::mem::take(&mut self.rate_text).of(per_second);
                    self.rate_text.text.clone()
                })
            }
            Fps::Hidden => None,
        };
        let shown = (at, fps, self.lights.read(cx).motion);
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

/// Returns the root view over a new workspace over the model of `list`, started as `boot`
/// says.
pub(crate) fn root(
    list: DeviceList,
    boot: Boot,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Shell> {
    let model = cx.new(|_| list);
    let board = board(model.clone());
    let shared = (model, Rc::clone(&board));
    let start = boot.start;
    let lights = cx.new(|cx| Lights::new(shared, boot, window, cx));
    if start == Start::Service {
        lights.update(cx, |lights, cx| lights.link_service(window, cx));
    }
    cx.new(|cx| Shell {
        lights,
        board,
        epoch: cx.background_executor().now(),
        rate: Rate::default(),
        rate_text: RateText::default(),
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
            reads: None,
            paint: Rc::new(|_, _, _, _, _| {}),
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

    /// Checks the frame rate's text: written for a number, kept as it is while the number
    /// stays, rewritten when it changes.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_rate_text_changes_only_with_the_number() {
        let sixty = RateText::default().of(60);
        assert_eq!(sixty.text, SharedString::from("60 fps"));
        let again = sixty.clone().of(60);
        assert_eq!(again, sixty);
        assert_eq!(again.of(59).text, SharedString::from("59 fps"));
        assert_eq!(RateText::default().of(0).text, SharedString::from("0 fps"));
    }

    /// Checks that a chain lost with its window never stalls another: a chain starts in
    /// window 2, window 2 closes before its tick runs, and window 1 asking still starts its
    /// own chain, once.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_lost_tick_never_stalls_another_window() {
        let (main, settings) = (WindowId::from(1), WindowId::from(2));
        let mut chains = Chains::default();
        assert!(chains.start(settings));
        assert!(!chains.start(settings));
        assert!(chains.start(main));
        assert!(!chains.start(main));
        chains.end(main);
        assert!(chains.start(main));
    }
}
