//! Where devices and their LEDs sit in the layout space, in whole layout units.
//!
//! A device takes a box laid out from its zones: each zone of fans is a column of fans, side by
//! side from the left, and each other zone a row under them. Every LED's point is its device's
//! place plus its offset in that box, so the same geometry draws the Layout page and feeds the
//! effects that run across the whole layout. All of it integer, so a point is the same on every
//! machine.

use crate::{Place, Ring, RoomPoint, Topology};

/// The layout space's width in layout units; every device box stays inside it.
pub const SPACE_WIDTH: i32 = 560;
/// The layout space's height in layout units.
pub const SPACE_HEIGHT: i32 = 400;
/// A fan's size in a device box.
pub const FAN: i32 = 32;
/// The gap between fans, and between the fan columns and the rows under them.
pub const FAN_GAP: i32 = 8;
/// The distance from a fan's centre to its outer ring's LEDs: 0.38 of a fan.
pub const OUTER_RADIUS: i32 = 12;
/// The distance from a fan's centre to its inner ring's LEDs: 0.22 of a fan.
pub const INNER_RADIUS: i32 = 7;
/// The width of a strip or single-light row.
pub const ROW_WIDTH: i32 = 160;
/// The height of one strip or single-light row.
pub const ROW_HEIGHT: i32 = 14;
/// The room kept free around a device when Aurion places it: its name and frame on the Layout
/// page fit in it.
pub const CLEARANCE: i32 = 60;
/// The step Aurion tries places at when it places a device.
const PLACE_STEP: i32 = 20;

/// A width and a height in layout units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct RoomSize {
    /// Units across.
    pub width: i32,
    /// Units down.
    pub height: i32,
}

/// Where a zone sits in its device's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    /// A column of fans whose left edge is this many units from the box's left.
    Column(i32),
    /// A row whose top edge is this many units from the box's top.
    Row(i32),
}

/// Walks a device's zones in order, giving each its [`Lane`]; holds only counters, so it
/// allocates nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lanes {
    /// Fan columns given so far.
    columns: i32,
    /// Rows given so far.
    rows: i32,
    /// Where the rows start: under the tallest fan column, or at the top when there is none.
    band: i32,
}

/// Returns the height of a column of `fans` fans.
fn column_height(fans: usize) -> i32 {
    let fans = i32::try_from(fans).unwrap_or(i32::MAX);
    (FAN + FAN_GAP)
        .saturating_mul(fans)
        .saturating_sub(FAN_GAP)
        .max(0)
}

impl Lanes {
    /// Returns the walk over the zones of `topologies`, in order.
    pub fn new<I: IntoIterator<Item = Topology>>(topologies: I) -> Self {
        let tallest = topologies
            .into_iter()
            .filter_map(|topology| match topology {
                Topology::Fans { fans, .. } => Some(column_height(fans.get())),
                Topology::Strip(_) | Topology::Single => None,
            })
            .max();
        Self {
            columns: 0,
            rows: 0,
            band: tallest.map_or(0, |height| height + FAN_GAP),
        }
    }

    /// Returns the lane of the next zone, of `topology`.
    pub fn next_lane(&mut self, topology: Topology) -> Lane {
        match topology {
            Topology::Fans { .. } => {
                let lane = Lane::Column((FAN + FAN_GAP).saturating_mul(self.columns));
                self.columns = self.columns.saturating_add(1);
                lane
            }
            Topology::Strip(_) | Topology::Single => {
                let lane = Lane::Row(
                    self.band
                        .saturating_add(ROW_HEIGHT.saturating_mul(self.rows)),
                );
                self.rows = self.rows.saturating_add(1);
                lane
            }
        }
    }
}

/// Returns the box a device with zones of `topologies` takes.
#[must_use]
pub fn footprint<I: IntoIterator<Item = Topology>>(topologies: I) -> RoomSize {
    let (mut columns, mut tallest, mut rows) = (0_i32, 0_i32, 0_i32);
    for topology in topologies {
        match topology {
            Topology::Fans { fans, .. } => {
                columns = columns.saturating_add(1);
                tallest = tallest.max(column_height(fans.get()));
            }
            Topology::Strip(_) | Topology::Single => rows = rows.saturating_add(1),
        }
    }
    let fan_width = (FAN + FAN_GAP)
        .saturating_mul(columns)
        .saturating_sub(FAN_GAP)
        .max(0);
    let row_width = if rows > 0 { ROW_WIDTH } else { 0 };
    let band = if columns > 0 && rows > 0 { FAN_GAP } else { 0 };
    RoomSize {
        width: fan_width.max(row_width),
        height: tallest + band + ROW_HEIGHT.saturating_mul(rows),
    }
}

/// Returns `radius` times the sine of `turns` = `part / whole` of a turn, rounded to the
/// nearest unit, by Bhaskara I's approximation (within 0.2% of the radius).
fn sine(part: i64, whole: i64, radius: i64) -> i64 {
    let whole = whole.max(1);
    let at = (2 * part).rem_euclid(2 * whole);
    let (sign, along) = if at < whole {
        (1, at)
    } else {
        (-1, at - whole)
    };
    let product = along * (whole - along);
    let top = 16 * product * radius;
    let bottom = (5 * whole * whole - 4 * product).max(1);
    sign * ((2 * top + bottom) / (2 * bottom))
}

/// Returns the offset of LED `place` of a zone in lane `lane` from its device box's top-left.
///
/// Rings start at 12 o'clock and run clockwise; a strip's LEDs spread evenly across its row,
/// each at the middle of its share; a single light sits in the middle of its row.
#[must_use]
pub fn led_offset(lane: Lane, place: Place) -> RoomPoint {
    let index = i64::from(place.along.index().0);
    let count = i64::from(place.along.count().value()).max(1);
    match (lane, place.ring) {
        (Lane::Column(left), Ring::Inner | Ring::Outer) => {
            let radius = i64::from(match place.ring {
                Ring::Inner => INNER_RADIUS,
                Ring::Outer | Ring::Run => OUTER_RADIUS,
            });
            let fan = i32::from(place.fan.map_or(0, |fan| fan.0));
            let centre_x = left + FAN / 2;
            let centre_y = (FAN + FAN_GAP) * fan + FAN / 2;
            let x = sine(index, count, radius);
            let y = -sine(4 * index + count, 4 * count, radius);
            RoomPoint::new(
                centre_x + i32::try_from(x).unwrap_or(0),
                centre_y + i32::try_from(y).unwrap_or(0),
            )
        }
        (Lane::Row(top) | Lane::Column(top), Ring::Run | Ring::Inner | Ring::Outer) => {
            let x = (2 * index + 1) * i64::from(ROW_WIDTH) / (2 * count);
            RoomPoint::new(i32::try_from(x).unwrap_or(0), top + ROW_HEIGHT / 2)
        }
    }
}

/// Returns `at` moved the least to keep a box of `size` inside the layout space.
#[must_use]
pub fn clamp(at: RoomPoint, size: RoomSize) -> RoomPoint {
    RoomPoint::new(
        at.x.clamp(0, (SPACE_WIDTH - size.width).max(0)),
        at.y.clamp(0, (SPACE_HEIGHT - size.height).max(0)),
    )
}

/// Returns the grid steps from 0 that fit in `room` units: `0..=room / PLACE_STEP`, none when
/// `room` is negative.
fn steps(room: i32) -> usize {
    usize::try_from(room / PLACE_STEP)
        .ok()
        .map_or(0, |last| last.saturating_add(1))
}

/// Returns the grid steps whose places `low..high` (both exclusive) lie in, held to `0..count`.
fn step_range(low: i32, high: i32, count: usize) -> std::ops::Range<usize> {
    let first = low.div_euclid(PLACE_STEP).saturating_add(1).max(0);
    let end = high
        .saturating_sub(1)
        .div_euclid(PLACE_STEP)
        .saturating_add(1)
        .max(0);
    let held = |step: i32| usize::try_from(step).unwrap_or(0).min(count);
    held(first)..held(end)
}

/// Returns the first free place for a box of `size`, reading top to bottom then left to right
/// in steps of [`PLACE_STEP`], kept [`CLEARANCE`] from every box in `taken`; `None` when the
/// space has no such place.
///
/// Each box in `taken` marks once the grid places it crowds, so the work is the grid plus the
/// marks, never the grid times the boxes.
#[must_use]
pub fn free_place(size: RoomSize, taken: &[(RoomPoint, RoomSize)]) -> Option<RoomPoint> {
    let columns = steps(SPACE_WIDTH.saturating_sub(size.width));
    let rows = steps(SPACE_HEIGHT.saturating_sub(size.height));
    let mut crowded = vec![false; columns.saturating_mul(rows)];
    for (other, other_size) in taken {
        let across = step_range(
            other.x.saturating_sub(size.width).saturating_sub(CLEARANCE),
            other
                .x
                .saturating_add(other_size.width)
                .saturating_add(CLEARANCE),
            columns,
        );
        let down = step_range(
            other
                .y
                .saturating_sub(size.height)
                .saturating_sub(CLEARANCE),
            other
                .y
                .saturating_add(other_size.height)
                .saturating_add(CLEARANCE),
            rows,
        );
        for column in across {
            for row in down.clone() {
                if let Some(mark) = crowded.get_mut(column.saturating_mul(rows).saturating_add(row))
                {
                    *mark = true;
                }
            }
        }
    }
    let free = crowded.iter().position(|mark| !mark)?;
    let at = |step: usize| i32::try_from(step).unwrap_or(0).saturating_mul(PLACE_STEP);
    Some(RoomPoint::new(
        at(free / rows.max(1)),
        at(free % rows.max(1)),
    ))
}

/// Returns places for boxes of `sizes` spread over the layout space.
///
/// They fill a grid of as many columns as the square root of their count rounds up to, each
/// box centred in its cell, in order across then down; `None` when two boxes would come
/// within [`CLEARANCE`] of each other.
#[must_use]
pub fn spread(sizes: &[RoomSize]) -> Option<Vec<RoomPoint>> {
    let count = i32::try_from(sizes.len()).ok()?;
    let columns = (1..=count.max(1))
        .find(|columns| columns.saturating_mul(*columns) >= count)
        .unwrap_or(1);
    let rows = count.saturating_add(columns - 1) / columns;
    let (cell_width, cell_height) = (SPACE_WIDTH / columns, SPACE_HEIGHT / rows.max(1));
    let mut placed: Vec<(RoomPoint, RoomSize)> = Vec::with_capacity(sizes.len());
    for (index, size) in (0..count).zip(sizes) {
        let (column, row) = (index % columns, index / columns);
        let centred = RoomPoint::new(
            column.saturating_mul(cell_width) + (cell_width - size.width) / 2,
            row.saturating_mul(cell_height) + (cell_height - size.height) / 2,
        );
        let at = clamp(centred, *size);
        if placed.iter().any(|other| crowds(at, *size, *other)) {
            return None;
        }
        placed.push((at, *size));
    }
    Some(placed.into_iter().map(|(at, _)| at).collect())
}

/// Returns whether a box of `size` at `at` comes within [`CLEARANCE`] of the box `other`.
fn crowds(at: RoomPoint, size: RoomSize, (other, other_size): (RoomPoint, RoomSize)) -> bool {
    let reach = |start: i32, length: i32| start.saturating_add(length).saturating_add(CLEARANCE);
    at.x < reach(other.x, other_size.width)
        && other.x < reach(at.x, size.width)
        && at.y < reach(other.y, other_size.height)
        && other.y < reach(at.y, size.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FanCount, LedCount, StripLength};

    /// Returns a zone of three fans with 8 inner and 12 outer LEDs, as on the SL-Infinity.
    fn port() -> Topology {
        Topology::Fans {
            fans: FanCount::clamped(3),
            inner: LedCount::clamped(8),
            outer: LedCount::clamped(12),
        }
    }

    /// Returns a strip zone of `count` LEDs on a 1024 header.
    ///
    /// # Panics
    ///
    /// When `count` is above 1024.
    fn strip(count: u16) -> Topology {
        Topology::Strip(
            StripLength::unset(LedCount::clamped(1024))
                .with_count(LedCount::clamped(count))
                .unwrap(),
        )
    }

    /// Checks device boxes: four ports of three fans, three strips, and a fan port over a strip.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn boxes_follow_the_zones() {
        let hub = footprint([port(); 4]);
        assert_eq!((hub.width, hub.height), (152, 112));
        let board = footprint([strip(10), strip(20), Topology::Single]);
        assert_eq!((board.width, board.height), (160, 42));
        let both = footprint([port(), strip(10)]);
        assert_eq!((both.width, both.height), (160, 134));
        assert_eq!(footprint([]), RoomSize::default());
    }

    /// Checks LED offsets: the outer ring of the second fan of the second column at 12, 3 and
    /// 6 o'clock, an inner LED at 3 o'clock, and strip LEDs at the middle of their shares.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn leds_sit_on_their_rings_and_rows() {
        let mut lanes = Lanes::new([port(), port(), strip(4)]);
        assert_eq!(lanes.next_lane(port()), Lane::Column(0));
        let second = lanes.next_lane(port());
        assert_eq!(second, Lane::Column(40));
        let row = lanes.next_lane(strip(4));
        assert_eq!(row, Lane::Row(120));
        let places: Vec<Place> = port().places().collect();
        let at = |serial: usize| led_offset(second, places[serial]);
        assert_eq!(at(28), RoomPoint::new(56, 44));
        assert_eq!(at(31), RoomPoint::new(68, 56));
        assert_eq!(at(34), RoomPoint::new(56, 68));
        assert_eq!(at(22), RoomPoint::new(63, 56));
        let strip_places: Vec<Place> = strip(4).places().collect();
        assert_eq!(led_offset(row, strip_places[0]), RoomPoint::new(20, 127));
        assert_eq!(led_offset(row, strip_places[3]), RoomPoint::new(140, 127));
    }

    /// Checks the sine approximation at the quarter turns and at a twelfth (sin 30 degrees is
    /// one half).
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn sine_hits_the_quarter_turns() {
        assert_eq!(sine(0, 12, 100), 0);
        assert_eq!(sine(3, 12, 100), 100);
        assert_eq!(sine(6, 12, 100), 0);
        assert_eq!(sine(9, 12, 100), -100);
        assert_eq!(sine(1, 12, 100), 50);
    }

    /// Checks that dragging past the right and bottom edges, or above and left of the space,
    /// keeps the whole box inside it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_box_stays_inside_the_space() {
        let hub = RoomSize {
            width: 152,
            height: 112,
        };
        assert_eq!(
            clamp(RoomPoint::new(900, 700), hub),
            RoomPoint::new(408, 288)
        );
        assert_eq!(clamp(RoomPoint::new(-30, -5), hub), RoomPoint::new(0, 0));
        assert_eq!(clamp(RoomPoint::new(100, 80), hub), RoomPoint::new(100, 80));
    }

    /// Checks free places: the first box at the corner, the next clear of it below, a fourth
    /// one still inside the space, and the corner when nothing fits.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn free_places_keep_clear_of_others() {
        let hub = RoomSize {
            width: 152,
            height: 112,
        };
        let board = RoomSize {
            width: 160,
            height: 42,
        };
        assert_eq!(free_place(hub, &[]), Some(RoomPoint::new(0, 0)));
        let first = [(RoomPoint::new(0, 0), hub)];
        assert_eq!(free_place(board, &first), Some(RoomPoint::new(0, 180)));
        let three = [
            (RoomPoint::new(0, 0), hub),
            (RoomPoint::new(0, 180), board),
            (RoomPoint::new(0, 280), board),
        ];
        assert_eq!(free_place(board, &three), Some(RoomPoint::new(220, 0)));
        let huge = RoomSize {
            width: 590,
            height: 400,
        };
        assert_eq!(free_place(huge, &first), None);
        let hubs: Vec<(RoomPoint, RoomSize)> = [(0, 0), (220, 0), (0, 180), (220, 180)]
            .map(|(x, y)| (RoomPoint::new(x, y), hub))
            .to_vec();
        assert_eq!(free_place(hub, &hubs), None);
        assert_eq!(free_place(board, &hubs), None);
    }

    /// Checks spreading: three boxes take three cells of a two by two grid, each centred, and
    /// boxes too large for their cells give none rather than overlap.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn spread_boxes_fill_the_space() {
        let hub = RoomSize {
            width: 152,
            height: 112,
        };
        let board = RoomSize {
            width: 160,
            height: 42,
        };
        let card = RoomSize {
            width: 160,
            height: 14,
        };
        assert_eq!(
            spread(&[hub, board, card]),
            Some(vec![
                RoomPoint::new(64, 44),
                RoomPoint::new(340, 79),
                RoomPoint::new(60, 293),
            ])
        );
        assert_eq!(spread(&[board]), Some(vec![RoomPoint::new(200, 179)]));
        assert_eq!(spread(&[]), Some(Vec::new()));
        assert_eq!(spread(&[hub; 5]), None);
    }
}
