//! The stage's arrangement: what each device is drawn as, how big the fans are and where the
//! devices without fans go.
//!
//! Everything fits the stage's real size down to the smallest fan; past that the arrangement
//! says it does not fit, and the stage scrolls with its scrollbar shown. Pure: devices and
//! sizes in, sizes out. The stage sizes every block it draws with [`Shape::size`], so what
//! this module measures is what is drawn.

use aurion_core::layout::{Lane, Lanes};
use aurion_proto::{Device, Status, Zone};

/// The gap between the stage's columns, and between the devices with fans and the others.
pub(crate) const COLUMN_GAP: f32 = 32.;
/// The gap between fans in a column, and between the devices without fans.
pub(crate) const FAN_GAP: f32 = 16.;
/// The padding around the stage's drawing.
pub(crate) const PADDING: f32 = 32.;
/// The padding inside a port column's selection outline.
pub(crate) const COLUMN_PADDING: f32 = 8.;
/// The width of a port column's selection outline, on each side.
pub(crate) const OUTLINE: f32 = 1.;
/// The gap between a port's fans and its label.
pub(crate) const LABEL_GAP: f32 = 8.;
/// The height of a label line.
pub(crate) const LINE: f32 = 16.;
/// The gap between a device's fan columns and its rows under them, and between two rows.
pub(crate) const ROW_GAP: f32 = 14.;
/// The height of a strip's dots or a single light's bar under its label.
pub(crate) const ROW_ART: f32 = 12.;
/// The gap between a row's label and its dots.
pub(crate) const ROW_LABEL_GAP: f32 = 4.;
/// The width of a device's rows beside other devices, and alone on the stage.
pub(crate) const ROW_WIDTH: (f32, f32) = (230., 420.);
/// The size of the placeholder of a device that is not drawn.
pub(crate) const PLACEHOLDER: (f32, f32) = (230., 64.);
/// The smallest and largest a fan is drawn.
pub(crate) const FAN_RANGE: (u16, u16) = (48, 120);
/// The smallest fan worth keeping the others at the side; below it they move under.
const SIDE_FAN_MIN: f32 = 72.;

/// What a device is drawn as on the stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    /// Its zones: a column per zone of fans, holding that many fans, side by side, then a row
    /// per strip and single light under them.
    Drawn {
        /// The fans in each fan zone, in zone order.
        columns: Vec<usize>,
        /// The strip and single-light zones.
        rows: usize,
    },
    /// A placeholder with its name and why it is not drawn.
    Placeholder,
}

/// Returns what `device` is drawn as: its zones while it lights, in the lanes
/// `aurion_core::layout` gives them, else a placeholder.
pub(crate) fn shape(device: &Device) -> Shape {
    match device.status() {
        Status::Ready => {
            let mut lanes = Lanes::new(device.zones().iter().map(Zone::topology));
            let mut columns = Vec::new();
            let mut rows = 0;
            for zone in device.zones() {
                match lanes.next_lane(zone.topology()) {
                    Lane::Fans { fans, .. } => columns.push(fans.get()),
                    Lane::Strip { .. } | Lane::Single { .. } => rows += 1,
                }
            }
            Shape::Drawn { columns, rows }
        }
        Status::NeedsSetup | Status::Unsupported => Shape::Placeholder,
    }
}

/// Returns the sum of `sizes` with `gap` between each two, or 0 for none.
fn spaced(sizes: impl Iterator<Item = f32>, gap: f32) -> f32 {
    sizes
        .fold(None, |total: Option<f32>, size| {
            Some(total.map_or(size, |total| total + gap + size))
        })
        .unwrap_or(0.)
}

/// Returns the size of a port column of `fans` fans `fan` across, its outline and label
/// included.
pub(crate) fn column(fan: f32, fans: usize) -> (f32, f32) {
    let frame = 2. * (COLUMN_PADDING + OUTLINE);
    let art = spaced((0..fans).map(|_| fan), FAN_GAP);
    (fan + frame, art + frame + LABEL_GAP + LINE)
}

impl Shape {
    /// Returns whether it is drawn with fan columns.
    pub(crate) fn has_fans(&self) -> bool {
        match self {
            Self::Drawn { columns, .. } => !columns.is_empty(),
            Self::Placeholder => false,
        }
    }

    /// Returns its size with fans `fan` across and rows `row` wide.
    pub(crate) fn size(&self, fan: f32, row: f32) -> (f32, f32) {
        match self {
            Self::Drawn { columns, rows } => {
                let width = spaced(columns.iter().map(|_| column(fan, 0).0), COLUMN_GAP);
                let height = columns
                    .iter()
                    .map(|fans| column(fan, *fans).1)
                    .fold(0., f32::max);
                let rows_height =
                    spaced((0..*rows).map(|_| ROW_ART + ROW_LABEL_GAP + LINE), ROW_GAP);
                let band = if height > 0. && rows_height > 0. {
                    ROW_GAP
                } else {
                    0.
                };
                let rows_width = if *rows > 0 { row } else { 0. };
                (width.max(rows_width), height + band + rows_height)
            }
            Self::Placeholder => PLACEHOLDER,
        }
    }
}

/// Where the devices without fans go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Others {
    /// None to place.
    Absent,
    /// In a column at the side of the devices with fans.
    Beside,
    /// In a row under them.
    Row,
    /// In a column under them, when a row is too wide.
    Column,
}

/// Whether an arrangement fits its stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Room {
    /// Everything fits inside the stage's padding.
    Fits,
    /// Even at the smallest fan it does not, so the stage scrolls and shows its scrollbar.
    Scrolls,
}

/// The arrangement: the fan size in whole pixels, where the devices without fans go, and
/// whether it fits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    /// The fan size.
    pub(crate) fan: f32,
    /// Where the others go.
    pub(crate) others: Others,
    /// Whether it fits the stage.
    pub(crate) room: Room,
}

/// Returns the size of the devices of `shapes` with fans, side by side, at fan `fan`.
fn with_fans(shapes: &[Shape], fan: f32) -> (f32, f32) {
    let sizes = shapes
        .iter()
        .filter(|shape| shape.has_fans())
        .map(|shape| shape.size(fan, ROW_WIDTH.0));
    let mut height = 0_f32;
    let width = spaced(
        sizes.map(|(width, tall)| {
            height = height.max(tall);
            width
        }),
        COLUMN_GAP,
    );
    (width, height)
}

/// Returns the size of the devices of `shapes` without fans placed as `others`; it allocates
/// nothing, as the fan size is searched for with it.
fn without_fans(shapes: &[Shape], others: Others) -> (f32, f32) {
    let sizes = || {
        shapes
            .iter()
            .filter(|shape| !shape.has_fans())
            .map(|shape| shape.size(0., ROW_WIDTH.0))
    };
    let widest = sizes().map(|size| size.0).fold(0., f32::max);
    let tallest = sizes().map(|size| size.1).fold(0., f32::max);
    match others {
        Others::Absent => (0., 0.),
        Others::Row => (spaced(sizes().map(|size| size.0), FAN_GAP), tallest),
        Others::Beside | Others::Column => (widest, spaced(sizes().map(|size| size.1), FAN_GAP)),
    }
}

/// Returns the size everything in `shapes` takes, fans `fan` across and the others placed as
/// `others` says, without the stage's padding.
pub(crate) fn extent((fan, others): (f32, Others), shapes: &[Shape]) -> (f32, f32) {
    let (fans_width, fans_height) = with_fans(shapes, fan);
    let (others_width, others_height) = without_fans(shapes, others);
    let gap = if fans_width > 0. && others_width > 0. {
        COLUMN_GAP
    } else {
        0.
    };
    match others {
        Others::Absent => (fans_width, fans_height),
        Others::Beside => (
            fans_width + gap + others_width,
            fans_height.max(others_height),
        ),
        Others::Row | Others::Column => (
            fans_width.max(others_width),
            fans_height + gap + others_height,
        ),
    }
}

/// Returns the arrangement of `shapes` placed as `others` inside `inner`: at the largest
/// whole-pixel fan within [`FAN_RANGE`] at which they fit, or at the smallest, scrolling, when
/// none does.
fn largest_fan(inner: (f32, f32), shapes: &[Shape], others: Others) -> Fit {
    let (least, most) = FAN_RANGE;
    let fits = |fan: f32| {
        let (width, height) = extent((fan, others), shapes);
        width <= inner.0 && height <= inner.1
    };
    let found = largest_where(least, most, |fan| fits(f32::from(fan))).map(f32::from);
    Fit {
        fan: found.unwrap_or_else(|| f32::from(least)),
        others,
        room: if found.is_some() {
            Room::Fits
        } else {
            Room::Scrolls
        },
    }
}

/// Returns the largest of `least..=most` for which `fits` holds, by binary search, for a
/// `fits` that holds up to some value and not past it; `None` when it holds for none.
fn largest_where(least: u16, most: u16, fits: impl Fn(u16) -> bool) -> Option<u16> {
    if !fits(least) {
        return None;
    }
    let (mut low, mut high) = (least, most);
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        if fits(middle) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    Some(low)
}

/// Returns the arrangement of `shapes` on a stage `width` by `height`.
///
/// The devices without fans go at the side while the fans stay at least [`SIDE_FAN_MIN`],
/// else in a row under the others when it fits, else in a column under them, which scrolls
/// when even that does not fit.
pub(crate) fn fit((width, height): (f32, f32), shapes: &[Shape]) -> Fit {
    let inner = (PADDING.mul_add(-2., width), PADDING.mul_add(-2., height));
    let at = |others| largest_fan(inner, shapes, others);
    if shapes.iter().all(Shape::has_fans) {
        return at(Others::Absent);
    }
    let beside = at(Others::Beside);
    if beside.fan >= SIDE_FAN_MIN && beside.room == Room::Fits {
        return beside;
    }
    let row = at(Others::Row);
    if row.room == Room::Fits {
        return row;
    }
    at(Others::Column)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a device drawn as `count` rows and no fans.
    fn rows(count: usize) -> Shape {
        Shape::Drawn {
            columns: Vec::new(),
            rows: count,
        }
    }

    /// Returns the samples' shapes: a hub of four ports of three fans, and two placeholders.
    fn samples() -> Vec<Shape> {
        vec![
            Shape::Drawn {
                columns: vec![3; 4],
                rows: 0,
            },
            Shape::Placeholder,
            Shape::Placeholder,
        ]
    }

    /// Checks a column's size: three 100 px fans, two 16 px gaps, an 18 px frame and a 24 px
    /// label.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_column_counts_its_real_fans() {
        assert_eq!(column(100., 3), (118., 374.));
        assert_eq!(column(100., 1), (118., 142.));
        assert_eq!(
            Shape::Drawn {
                columns: vec![1, 2],
                rows: 1
            }
            .size(50., 230.),
            (230., 204.)
        );
        assert_eq!(rows(2).size(80., 230.), (230., 78.));
    }

    /// Returns the hub with long ports and a board of rows beside a placeholder: too much for
    /// the smallest stages even at the smallest fan.
    fn mixed() -> Vec<Shape> {
        vec![
            Shape::Drawn {
                columns: vec![4, 2, 1],
                rows: 1,
            },
            rows(3),
            Shape::Placeholder,
        ]
    }

    /// Checks written-out arrangements of the samples.
    ///
    /// 640 by 600 puts the placeholders in a row under 102 px fans; a wide stage keeps them
    /// beside at the largest fan; a narrow stage puts them in a column under 61 px fans; and a
    /// lone hub has the stage to itself.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn arrangements_fit_their_stage() {
        let small = fit((640., 600.), &samples());
        assert_eq!(
            small,
            Fit {
                fan: 102.,
                others: Others::Row,
                room: Room::Fits,
            }
        );
        assert_eq!(extent((small.fan, small.others), &samples()), (576., 476.));
        let wide = fit((1600., 1000.), &samples());
        assert_eq!(
            wide,
            Fit {
                fan: 120.,
                others: Others::Beside,
                room: Room::Fits,
            }
        );
        assert_eq!(extent((wide.fan, wide.others), &samples()), (910., 434.));
        let narrow = fit((478., 542.), &samples());
        assert_eq!(
            narrow,
            Fit {
                fan: 61.,
                others: Others::Column,
                room: Room::Fits,
            }
        );
        assert_eq!(
            extent((narrow.fan, narrow.others), &samples()),
            (412., 433.)
        );
        let hub = samples().into_iter().take(1).collect::<Vec<_>>();
        assert_eq!(
            fit((640., 600.), &hub),
            Fit {
                fan: 102.,
                others: Others::Absent,
                room: Room::Fits,
            }
        );
    }

    /// Checks the binary search: the largest value that fits, at either end of the range too,
    /// and none when even the least does not.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_search_finds_the_largest_fit() {
        assert_eq!(largest_where(48, 120, |fan| fan <= 87), Some(87));
        assert_eq!(largest_where(48, 120, |fan| fan <= 500), Some(120));
        assert_eq!(largest_where(48, 120, |fan| fan <= 48), Some(48));
        assert_eq!(largest_where(48, 120, |fan| fan < 48), None);
    }

    /// Checks a stage too small for everything even at the smallest fan: the arrangement says
    /// it scrolls, at 48 px fans in a column, 108 px taller than the stage's inside.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn too_much_for_the_stage_scrolls() {
        let arranged = fit((460., 520.), &mixed());
        assert_eq!(
            arranged,
            Fit {
                fan: 48.,
                others: Others::Column,
                room: Room::Scrolls,
            }
        );
        assert_eq!(extent((48., Others::Column), &mixed()), (262., 564.));
    }

    /// Checks that a port of five fans sizes the stage by its real height, where three fans a
    /// port would have overflowed it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn tall_ports_shrink_the_fans() {
        let tall = vec![Shape::Drawn {
            columns: vec![5, 1],
            rows: 2,
        }];
        let arranged = fit((800., 700.), &tall);
        assert_eq!(arranged.fan, 87.);
        let (_, height) = extent((arranged.fan, arranged.others), &tall);
        assert!(height <= 700. - 64.);
    }

    /// Checks that nothing overflows a stage unannounced, from the minimum window's up.
    ///
    /// Every arrangement of the samples fits each stage, measured by the sizes the stage draws
    /// with; one of a hub with long ports and a board of rows fits exactly when it says so,
    /// and otherwise says it scrolls.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn nothing_overflows_from_the_minimum_up() {
        for (shapes, always) in [(samples(), true), (mixed(), false)] {
            for width in (460..=1700).step_by(37) {
                for height in (520..=1100).step_by(41) {
                    let stage = (
                        f32::from(u16::try_from(width).unwrap()),
                        f32::from(u16::try_from(height).unwrap()),
                    );
                    let arranged = fit(stage, &shapes);
                    let (used_width, used_height) =
                        extent((arranged.fan, arranged.others), &shapes);
                    let fits = PADDING.mul_add(2., used_width) <= stage.0
                        && PADDING.mul_add(2., used_height) <= stage.1;
                    assert!(fits || !always, "{stage:?} {arranged:?}");
                    assert_eq!(fits, arranged.room == Room::Fits, "{stage:?} {arranged:?}");
                }
            }
        }
    }
}
