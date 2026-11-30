//! Where devices and their LEDs sit in the layout space, in whole layout units.
//!
//! A device takes a box laid out from its zones: each zone of fans is a column of fans, side by
//! side from the left, and each other zone a row under them. Every LED's point is its device's
//! place plus its offset in that box, so the same geometry places what a client draws and
//! feeds the effects that run across the whole layout. All of it integer, so a point is the
//! same on every machine.

use crate::{FanCount, FanIndex, LedCount, Place, Ring, RoomPoint, StripLength, Topology};

/// The layout space's least size, in layout units: the space grows past it only to hold a
/// device box larger than it, so every box stays inside.
pub const SPACE: RoomSize = RoomSize {
    width: 560,
    height: 400,
};
/// The longest side a box or the space may have, in layout units: past any box a capped device
/// list makes, low enough that no arithmetic on a side overflows.
pub const MAX_SIDE: i32 = 4096;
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
/// The room kept free around a device when Aurion places it, so a client can draw its name
/// and frame there.
pub const CLEARANCE: i32 = 60;
/// The step Aurion tries places at when it places a device.
const PLACE_STEP: i32 = 20;

/// A width and a height in layout units, each `0..=MAX_SIDE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct RoomSize {
    /// Units across; `0..=MAX_SIDE`.
    width: i32,
    /// Units down; `0..=MAX_SIDE`.
    height: i32,
}

impl RoomSize {
    /// Returns the size `width` by `height`, or `None` when a side is negative or above
    /// [`MAX_SIDE`].
    #[must_use]
    pub const fn new(width: i32, height: i32) -> Option<Self> {
        if width >= 0 && width <= MAX_SIDE && height >= 0 && height <= MAX_SIDE {
            Some(Self { width, height })
        } else {
            None
        }
    }

    /// Returns the size with each side held to `0..=MAX_SIDE`.
    fn held(width: i32, height: i32) -> Self {
        Self {
            width: width.clamp(0, MAX_SIDE),
            height: height.clamp(0, MAX_SIDE),
        }
    }

    /// Returns the units across.
    #[must_use]
    pub const fn width(self) -> i32 {
        self.width
    }

    /// Returns the units down.
    #[must_use]
    pub const fn height(self) -> i32 {
        self.height
    }
}

/// Returns the layout space that holds boxes of `sizes`: [`SPACE`], grown on each side to the
/// largest box's.
#[must_use]
pub fn space_for<I: IntoIterator<Item = RoomSize>>(sizes: I) -> RoomSize {
    sizes.into_iter().fold(SPACE, |space, size| RoomSize {
        width: space.width.max(size.width),
        height: space.height.max(size.height),
    })
}

/// Where a zone sits in its device's box, holding the zone's own counts, so a lane and the
/// shape it is drawn as always agree; [`Lanes`] gives each zone its lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    /// A column of fans.
    Fans {
        /// Units from the box's left to the column's left edge.
        left: i32,
        /// Fans in the column.
        fans: FanCount,
        /// LEDs on each fan's inner ring.
        inner: LedCount,
        /// LEDs on each fan's outer ring.
        outer: LedCount,
    },
    /// A strip's row.
    Strip {
        /// Units from the box's top to the row's top edge.
        top: i32,
        /// The strip's length.
        length: StripLength,
    },
    /// A single light's row.
    Single {
        /// Units from the box's top to the row's top edge.
        top: i32,
    },
}

impl Lane {
    /// Returns the zone's topology.
    #[must_use]
    pub const fn topology(self) -> Topology {
        match self {
            Self::Fans {
                fans, inner, outer, ..
            } => Topology::Fans { fans, inner, outer },
            Self::Strip { length, .. } => Topology::Strip(length),
            Self::Single { .. } => Topology::Single,
        }
    }

    /// Returns the centre of fan `fan` of a column of fans, from the box's top-left; `None`
    /// for a row.
    #[must_use]
    pub fn fan_centre(self, fan: FanIndex) -> Option<RoomPoint> {
        match self {
            Self::Fans { left, .. } => Some(fan_centre(left, fan)),
            Self::Strip { .. } | Self::Single { .. } => None,
        }
    }

    /// Returns each LED of the zone, in the order its colours are held, with its offset from
    /// the box's top-left.
    ///
    /// Rings start at 12 o'clock and run clockwise; a strip's LEDs spread evenly across its
    /// row, each at the middle of its share; a single light sits in the middle of its row.
    pub fn leds(self) -> impl Iterator<Item = (Place, RoomPoint)> {
        self.topology()
            .places()
            .map(move |place| (place, self.offset(place)))
    }

    /// Returns the offset of LED `place` of this zone from the box's top-left.
    fn offset(self, place: Place) -> RoomPoint {
        let index = i64::from(place.along.index().0);
        let count = i64::from(place.along.count().value()).max(1);
        match self {
            Self::Fans { left, .. } => {
                let centre = fan_centre(left, place.fan.unwrap_or(FanIndex(0)));
                let radius = i64::from(match place.ring {
                    Ring::Inner => INNER_RADIUS,
                    Ring::Outer | Ring::Run => OUTER_RADIUS,
                });
                let x = sine(index, count, radius);
                let y = -sine(4 * index + count, 4 * count, radius);
                RoomPoint::new(
                    centre.x.saturating_add(i32::try_from(x).unwrap_or(0)),
                    centre.y.saturating_add(i32::try_from(y).unwrap_or(0)),
                )
            }
            Self::Strip { top, .. } | Self::Single { top } => {
                let x = (2 * index + 1) * i64::from(ROW_WIDTH) / (2 * count);
                RoomPoint::new(
                    i32::try_from(x).unwrap_or(0),
                    top.saturating_add(ROW_HEIGHT / 2),
                )
            }
        }
    }
}

/// Returns the centre of fan `fan` of a column whose left edge is `left`, from the box's
/// top-left.
fn fan_centre(left: i32, fan: FanIndex) -> RoomPoint {
    RoomPoint::new(
        left.saturating_add(FAN / 2),
        (FAN + FAN_GAP)
            .saturating_mul(i32::from(fan.0))
            .saturating_add(FAN / 2),
    )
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
            band: tallest.map_or(0, |height| height.saturating_add(FAN_GAP)),
        }
    }

    /// Returns the lane of the next zone, of `topology`.
    pub fn next_lane(&mut self, topology: Topology) -> Lane {
        let top = self
            .band
            .saturating_add(ROW_HEIGHT.saturating_mul(self.rows));
        match topology {
            Topology::Fans { fans, inner, outer } => {
                let left = (FAN + FAN_GAP).saturating_mul(self.columns);
                self.columns = self.columns.saturating_add(1);
                Lane::Fans {
                    left,
                    fans,
                    inner,
                    outer,
                }
            }
            Topology::Strip(length) => {
                self.rows = self.rows.saturating_add(1);
                Lane::Strip { top, length }
            }
            Topology::Single => {
                self.rows = self.rows.saturating_add(1);
                Lane::Single { top }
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
    RoomSize::held(
        fan_width.max(row_width),
        tallest
            .saturating_add(band)
            .saturating_add(ROW_HEIGHT.saturating_mul(rows)),
    )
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

/// Returns `at` moved the least to keep a box of `size` inside the layout space `space`.
#[must_use]
pub fn clamp(at: RoomPoint, size: RoomSize, space: RoomSize) -> RoomPoint {
    RoomPoint::new(
        at.x.clamp(0, (space.width - size.width).max(0)),
        at.y.clamp(0, (space.height - size.height).max(0)),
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

/// Returns the first free place in `space` for a box of `size`, reading top to bottom then
/// left to right in steps of [`PLACE_STEP`], kept [`CLEARANCE`] from every box in `taken`;
/// `None` when the space has no such place.
///
/// Each box in `taken` marks once the grid places it crowds, so the work is the grid plus the
/// marks, never the grid times the boxes.
#[must_use]
pub fn free_place(
    size: RoomSize,
    taken: &[(RoomPoint, RoomSize)],
    space: RoomSize,
) -> Option<RoomPoint> {
    let columns = steps(space.width.saturating_sub(size.width));
    let rows = steps(space.height.saturating_sub(size.height));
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

/// Returns places for boxes of `sizes` spread over the layout space `space`.
///
/// They fill a grid of as many columns as the square root of their count rounds up to, each
/// box centred in its cell, in order across then down; `None` when two boxes would come
/// within [`CLEARANCE`] of each other.
#[must_use]
pub fn spread(sizes: &[RoomSize], space: RoomSize) -> Option<Vec<RoomPoint>> {
    let count = i32::try_from(sizes.len()).ok()?;
    let columns = (1..=count.max(1))
        .find(|columns| columns.saturating_mul(*columns) >= count)
        .unwrap_or(1);
    let rows = count.saturating_add(columns - 1) / columns;
    let (cell_width, cell_height) = (space.width / columns, space.height / rows.max(1));
    let mut placed: Vec<(RoomPoint, RoomSize)> = Vec::with_capacity(sizes.len());
    for (index, size) in (0..count).zip(sizes) {
        let (column, row) = (index % columns, index / columns);
        let centred = RoomPoint::new(
            column
                .saturating_mul(cell_width)
                .saturating_add((cell_width - size.width) / 2),
            row.saturating_mul(cell_height)
                .saturating_add((cell_height - size.height) / 2),
        );
        let at = clamp(centred, *size, space);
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

    /// Returns the size `width` by `height`.
    ///
    /// # Panics
    ///
    /// When a side is outside `0..=MAX_SIDE`.
    fn size(width: i32, height: i32) -> RoomSize {
        RoomSize::new(width, height).unwrap()
    }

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
        assert_eq!(footprint([port(); 4]), size(152, 112));
        assert_eq!(
            footprint([strip(10), strip(20), Topology::Single]),
            size(160, 42)
        );
        assert_eq!(footprint([port(), strip(10)]), size(160, 134));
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
        let mut lanes = Lanes::new([port(), port(), strip(4), Topology::Single]);
        let first = lanes.next_lane(port());
        assert!(matches!(first, Lane::Fans { left: 0, .. }));
        let second = lanes.next_lane(port());
        assert!(matches!(second, Lane::Fans { left: 40, .. }));
        assert_eq!(second.topology(), port());
        let row = lanes.next_lane(strip(4));
        assert!(matches!(row, Lane::Strip { top: 120, .. }));
        assert_eq!(lanes.next_lane(Topology::Single), Lane::Single { top: 134 });
        let offsets: Vec<RoomPoint> = second.leds().map(|(_, offset)| offset).collect();
        assert_eq!(offsets.len(), 60);
        assert_eq!(offsets[28], RoomPoint::new(56, 44));
        assert_eq!(offsets[31], RoomPoint::new(68, 56));
        assert_eq!(offsets[34], RoomPoint::new(56, 68));
        assert_eq!(offsets[22], RoomPoint::new(63, 56));
        assert_eq!(second.fan_centre(FanIndex(1)), Some(RoomPoint::new(56, 56)));
        let strip_offsets: Vec<RoomPoint> = row.leds().map(|(_, offset)| offset).collect();
        assert_eq!(
            strip_offsets,
            [
                RoomPoint::new(20, 127),
                RoomPoint::new(60, 127),
                RoomPoint::new(100, 127),
                RoomPoint::new(140, 127)
            ]
        );
        assert_eq!(row.fan_centre(FanIndex(0)), None);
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
        let hub = size(152, 112);
        assert_eq!(
            clamp(RoomPoint::new(900, 700), hub, SPACE),
            RoomPoint::new(408, 288)
        );
        assert_eq!(
            clamp(RoomPoint::new(-30, -5), hub, SPACE),
            RoomPoint::new(0, 0)
        );
        assert_eq!(
            clamp(RoomPoint::new(100, 80), hub, SPACE),
            RoomPoint::new(100, 80)
        );
        assert_eq!(
            clamp(RoomPoint::new(i32::MAX, i32::MIN), hub, SPACE),
            RoomPoint::new(408, 0)
        );
    }

    /// Checks free places: the first box at the corner, the next clear of it below, a fourth
    /// one still inside the space, and the corner when nothing fits.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn free_places_keep_clear_of_others() {
        let (hub, board) = (size(152, 112), size(160, 42));
        assert_eq!(free_place(hub, &[], SPACE), Some(RoomPoint::new(0, 0)));
        let first = [(RoomPoint::new(0, 0), hub)];
        assert_eq!(
            free_place(board, &first, SPACE),
            Some(RoomPoint::new(0, 180))
        );
        let three = [
            (RoomPoint::new(0, 0), hub),
            (RoomPoint::new(0, 180), board),
            (RoomPoint::new(0, 280), board),
        ];
        assert_eq!(
            free_place(board, &three, SPACE),
            Some(RoomPoint::new(220, 0))
        );
        assert_eq!(free_place(size(590, 400), &first, SPACE), None);
        let hubs: Vec<(RoomPoint, RoomSize)> = [(0, 0), (220, 0), (0, 180), (220, 180)]
            .map(|(x, y)| (RoomPoint::new(x, y), hub))
            .to_vec();
        assert_eq!(free_place(hub, &hubs, SPACE), None);
        assert_eq!(free_place(board, &hubs, SPACE), None);
    }

    /// Checks spreading: three boxes take three cells of a two by two grid, each centred, and
    /// boxes too large for their cells give none rather than overlap.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn spread_boxes_fill_the_space() {
        let (hub, board, card) = (size(152, 112), size(160, 42), size(160, 14));
        assert_eq!(
            spread(&[hub, board, card], SPACE),
            Some(vec![
                RoomPoint::new(64, 44),
                RoomPoint::new(340, 79),
                RoomPoint::new(60, 293),
            ])
        );
        assert_eq!(
            spread(&[board], SPACE),
            Some(vec![RoomPoint::new(200, 179)])
        );
        assert_eq!(spread(&[], SPACE), Some(Vec::new()));
        assert_eq!(spread(&[hub; 5], SPACE), None);
    }

    /// Checks sizes and the space: a side outside `0..=MAX_SIDE` is refused, and the space
    /// grows to hold a zone of sixteen fans (632 units tall) and a 32-row board, never shrinks
    /// below its least size.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_space_holds_its_largest_box() {
        assert_eq!(RoomSize::new(-1, 10), None);
        assert_eq!(RoomSize::new(10, MAX_SIDE + 1), None);
        let sixteen = Topology::Fans {
            fans: FanCount::clamped(16),
            inner: LedCount::clamped(8),
            outer: LedCount::clamped(12),
        };
        let tall = footprint([sixteen]);
        assert_eq!(tall, size(32, 632));
        let rows = footprint([Topology::Single; 32]);
        assert_eq!(rows, size(160, 448));
        assert_eq!(space_for([tall, rows]), size(560, 632));
        assert_eq!(space_for([]), SPACE);
        let inside = clamp(RoomPoint::new(900, 900), tall, space_for([tall]));
        assert_eq!(inside, RoomPoint::new(528, 0));
    }
}
