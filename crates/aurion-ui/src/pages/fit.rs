//! The stage's arrangement: what each device is drawn as, how big the fans are and where the
//! devices without fans go.
//!
//! A device's fan ports are rows of fans stacked down, labelled with their port's name when
//! the device has the stage to itself; a device that needs its LED counts is its headers as
//! strips of unknown length over its fault line; one Aurion cannot drive is a dimmed card.
//! Everything fits the stage's real size down to the smallest fan; past that the arrangement
//! says it does not fit, and the stage scrolls with its scrollbar shown. Pure: devices and
//! sizes in, sizes out. The stage sizes every block it draws with [`Shape::size`], so what
//! this module measures is what is drawn.

use aurion_core::layout::{Lane, Lanes};
use aurion_proto::{Device, Status, Zone};

/// The gap between the devices with fans and the others.
pub(crate) const COLUMN_GAP: f32 = 48.;
/// The gap between the devices without fans.
pub(crate) const OTHERS_GAP: f32 = 24.;
/// The gap between the fans of a port, frame to frame.
pub(crate) const FAN_GAP: f32 = 2.;
/// The padding around the stage's drawing.
pub(crate) const PADDING: f32 = 32.;
/// The width of a port's label at the left of its fans, when ports are labelled.
pub(crate) const PORT_LABEL: f32 = 48.;
/// The gap between a port's label and its fans.
pub(crate) const PORT_LABEL_GAP: f32 = 18.;
/// The height of a label line.
pub(crate) const LINE: f32 = 16.;
/// The gap between a device's fan ports and its rows under them, and between two rows.
pub(crate) const ROW_GAP: f32 = 14.;
/// The height of a strip's dots or a single light's bar under its label.
pub(crate) const ROW_ART: f32 = 12.;
/// The gap between a row's label and its dots.
pub(crate) const ROW_LABEL_GAP: f32 = 4.;
/// The width of a device's rows beside other devices, and alone on the stage.
pub(crate) const ROW_WIDTH: (f32, f32) = (230., 420.);
/// The width of a device that needs its LED counts, and of the card Aurion has no driver for.
pub(crate) const OTHER_WIDTH: f32 = 266.;
/// The pitch of a header's row in a device that needs its LED counts.
pub(crate) const HEADER_PITCH: f32 = 35.;
/// The room under the headers for the fault line and its action.
pub(crate) const FAULT_ROOM: f32 = 48.;
/// The height of the card Aurion has no driver for, its caption's room included.
pub(crate) const NO_DRIVER_HEIGHT: f32 = 140.;
/// The smallest and largest a fan is drawn.
pub(crate) const FAN_RANGE: (u16, u16) = (40, 240);
/// The smallest fan worth keeping the others at the side; below it they move under.
const SIDE_FAN_MIN: f32 = 72.;

/// Whether the ports carry their names at their left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Labels {
    /// Named, 26 px apart: a device with the stage to itself.
    Named,
    /// Bare, 12 px apart: every device at one scale.
    Bare,
}

impl Labels {
    /// Returns the gap between two ports.
    pub(crate) const fn gap(self) -> f32 {
        match self {
            Self::Named => 26.,
            Self::Bare => 12.,
        }
    }

    /// Returns the room the labels take at the ports' left.
    const fn room(self) -> f32 {
        match self {
            Self::Named => PORT_LABEL + PORT_LABEL_GAP,
            Self::Bare => 0.,
        }
    }
}

/// What a device is drawn as on the stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    /// Its zones: a row per zone of fans, holding that many fans, stacked down, then a row per
    /// strip and single light under them.
    Drawn {
        /// The fans in each fan zone, in zone order.
        ports: Vec<usize>,
        /// The strip and single-light zones.
        rows: usize,
    },
    /// A device that needs its LED counts: its headers as strips of unknown length, then its
    /// fault line.
    Unset {
        /// Its headers.
        rows: usize,
    },
    /// A device Aurion has no driver for: a dimmed card and a line saying so.
    NoDriver,
}

/// Returns what `device` is drawn as: its zones while it lights, in the lanes
/// `aurion_core::layout` gives them; its headers while it needs its counts; else the card.
pub(crate) fn shape(device: &Device) -> Shape {
    match device.status() {
        Status::Ready => {
            let mut lanes = Lanes::new(device.zones().iter().map(Zone::topology));
            let mut ports = Vec::new();
            let mut rows = 0;
            for zone in device.zones() {
                match lanes.next_lane(zone.topology()) {
                    Lane::Fans { fans, .. } => ports.push(fans.get()),
                    Lane::Strip { .. } | Lane::Single { .. } => rows += 1,
                }
            }
            Shape::Drawn { ports, rows }
        }
        Status::NeedsSetup => Shape::Unset {
            rows: device.zones().len(),
        },
        Status::Unsupported => Shape::NoDriver,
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

/// Returns the size of a port of `fans` fans `fan` across, side by side.
pub(crate) fn port_row(fan: f32, fans: usize) -> (f32, f32) {
    (spaced((0..fans).map(|_| fan), FAN_GAP), fan)
}

/// Returns the count of `count` as a float, for sizes.
fn many(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

impl Shape {
    /// Returns whether it is drawn with fans.
    pub(crate) fn has_fans(&self) -> bool {
        match self {
            Self::Drawn { ports, .. } => !ports.is_empty(),
            Self::Unset { .. } | Self::NoDriver => false,
        }
    }

    /// Returns its size with fans `fan` across, rows `row` wide and its ports labelled as
    /// `labels` says.
    pub(crate) fn size(&self, fan: f32, row: f32, labels: Labels) -> (f32, f32) {
        match self {
            Self::Drawn { ports, rows } => {
                let label = if ports.is_empty() { 0. } else { labels.room() };
                let width = ports
                    .iter()
                    .map(|fans| port_row(fan, *fans).0)
                    .fold(0., f32::max)
                    + label;
                let height = spaced(ports.iter().map(|_| fan), labels.gap());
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
            Self::Unset { rows } => (OTHER_WIDTH, HEADER_PITCH.mul_add(many(*rows), FAULT_ROOM)),
            Self::NoDriver => (OTHER_WIDTH, NO_DRIVER_HEIGHT),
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

/// Returns the size of the devices of `shapes` with fans, side by side, at fan `fan`, their
/// ports labelled as `labels` says.
fn with_fans(shapes: &[Shape], fan: f32, labels: Labels) -> (f32, f32) {
    let sizes = shapes
        .iter()
        .filter(|shape| shape.has_fans())
        .map(|shape| shape.size(fan, ROW_WIDTH.0, labels));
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
            .map(|shape| shape.size(0., ROW_WIDTH.0, Labels::Bare))
    };
    let widest = sizes().map(|size| size.0).fold(0., f32::max);
    let tallest = sizes().map(|size| size.1).fold(0., f32::max);
    match others {
        Others::Absent => (0., 0.),
        Others::Row => (spaced(sizes().map(|size| size.0), OTHERS_GAP), tallest),
        Others::Beside | Others::Column => (widest, spaced(sizes().map(|size| size.1), OTHERS_GAP)),
    }
}

/// Returns the size everything in `shapes` takes, fans `fan` across, the others placed as
/// `others` says and the ports labelled as `labels` says, without the stage's padding.
pub(crate) fn extent((fan, others): (f32, Others), shapes: &[Shape], labels: Labels) -> (f32, f32) {
    let (fans_width, fans_height) = with_fans(shapes, fan, labels);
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
fn largest_fan(inner: (f32, f32), (shapes, labels): (&[Shape], Labels), others: Others) -> Fit {
    let (least, most) = FAN_RANGE;
    let fits = |fan: f32| {
        let (width, height) = extent((fan, others), shapes, labels);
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

/// Returns the arrangement of `shapes` on a stage `width` by `height`, their ports labelled as
/// `labels` says.
///
/// The devices without fans go at the side while the fans stay at least [`SIDE_FAN_MIN`],
/// else in a row under the others when it fits, else in a column under them, which scrolls
/// when even that does not fit.
pub(crate) fn fit((width, height): (f32, f32), shapes: &[Shape], labels: Labels) -> Fit {
    let inner = (PADDING.mul_add(-2., width), PADDING.mul_add(-2., height));
    let at = |others| largest_fan(inner, (shapes, labels), others);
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
            ports: Vec::new(),
            rows: count,
        }
    }

    /// Returns the samples' shapes: a hub of four ports of three fans, a board of three
    /// headers waiting for its counts, and a card with no driver.
    fn samples() -> Vec<Shape> {
        vec![
            Shape::Drawn {
                ports: vec![3; 4],
                rows: 0,
            },
            Shape::Unset { rows: 3 },
            Shape::NoDriver,
        ]
    }

    /// Checks the sizes: a port of three 100 px fans with two 2 px gaps; ports stacked 12 px
    /// apart bare and 26 px apart named, with a 66 px label column; rows under them; a board of
    /// three headers; the card.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_port_counts_its_real_fans() {
        assert_eq!(port_row(100., 3), (304., 100.));
        assert_eq!(port_row(100., 1), (100., 100.));
        let two = Shape::Drawn {
            ports: vec![1, 2],
            rows: 1,
        };
        assert_eq!(two.size(50., 230., Labels::Bare), (230., 158.));
        assert_eq!(two.size(50., 230., Labels::Named), (230., 172.));
        assert_eq!(rows(2).size(80., 230., Labels::Named), (230., 78.));
        assert_eq!(
            Shape::Unset { rows: 3 }.size(0., 230., Labels::Bare),
            (266., 153.)
        );
        assert_eq!(Shape::NoDriver.size(0., 230., Labels::Bare), (266., 140.));
    }

    /// Returns the hub with long ports and a board of rows beside the card: too much for the
    /// smallest stages even at the smallest fan.
    fn mixed() -> Vec<Shape> {
        vec![
            Shape::Drawn {
                ports: vec![4, 2, 1],
                rows: 1,
            },
            rows(3),
            Shape::NoDriver,
        ]
    }

    /// Checks written-out arrangements of the samples.
    ///
    /// 640 by 600 keeps the others beside 86 px fans; a wide stage keeps them beside at 225 px,
    /// as tall as the hub can be; a narrow stage cannot hold them even in a column and
    /// scrolls; and a lone hub with named ports has the stage to itself.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn arrangements_fit_their_stage() {
        let small = fit((640., 600.), &samples(), Labels::Bare);
        assert_eq!(
            small,
            Fit {
                fan: 86.,
                others: Others::Beside,
                room: Room::Fits,
            }
        );
        assert_eq!(
            extent((small.fan, small.others), &samples(), Labels::Bare),
            (576., 380.)
        );
        let wide = fit((1600., 1000.), &samples(), Labels::Bare);
        assert_eq!(
            wide,
            Fit {
                fan: 225.,
                others: Others::Beside,
                room: Room::Fits,
            }
        );
        assert_eq!(
            extent((wide.fan, wide.others), &samples(), Labels::Bare),
            (993., 936.)
        );
        let narrow = fit((478., 542.), &samples(), Labels::Bare);
        assert_eq!(
            narrow,
            Fit {
                fan: 40.,
                others: Others::Column,
                room: Room::Scrolls,
            }
        );
        let hub = samples().into_iter().take(1).collect::<Vec<_>>();
        assert_eq!(
            fit((640., 600.), &hub, Labels::Named),
            Fit {
                fan: 114.,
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
        assert_eq!(largest_where(40, 240, |fan| fan <= 87), Some(87));
        assert_eq!(largest_where(40, 240, |fan| fan <= 500), Some(240));
        assert_eq!(largest_where(40, 240, |fan| fan <= 40), Some(40));
        assert_eq!(largest_where(40, 240, |fan| fan < 40), None);
    }

    /// Checks a stage too small for everything even at the smallest fan: the arrangement says
    /// it scrolls, at 40 px fans in a column, 70 px taller than the stage's inside.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn too_much_for_the_stage_scrolls() {
        let arranged = fit((460., 520.), &mixed(), Labels::Bare);
        assert_eq!(
            arranged,
            Fit {
                fan: 40.,
                others: Others::Column,
                room: Room::Scrolls,
            }
        );
        assert_eq!(
            extent((40., Others::Column), &mixed(), Labels::Bare),
            (266., 526.)
        );
    }

    /// Checks that a port of five fans sizes the stage by its real width.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn long_ports_shrink_the_fans() {
        let long = vec![Shape::Drawn {
            ports: vec![5, 1],
            rows: 2,
        }];
        let arranged = fit((800., 700.), &long, Labels::Bare);
        assert_eq!(arranged.fan, 145.);
        let (width, _) = extent((arranged.fan, arranged.others), &long, Labels::Bare);
        assert_eq!(width, 733.);
    }

    /// Checks that nothing overflows a stage unannounced, from the minimum window's up.
    ///
    /// Every arrangement of the samples fits each stage from the minimum window's All lights
    /// stage up, measured by the sizes the stage draws with; one of a hub with long ports and
    /// a board of rows fits exactly when it says so, and otherwise says it scrolls.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn nothing_overflows_from_the_minimum_up() {
        for (shapes, always) in [(samples(), true), (mixed(), false)] {
            for width in (490..=1700).step_by(37) {
                for height in (630..=1100).step_by(41) {
                    let stage = (
                        f32::from(u16::try_from(width).unwrap()),
                        f32::from(u16::try_from(height).unwrap()),
                    );
                    let arranged = fit(stage, &shapes, Labels::Bare);
                    let (used_width, used_height) =
                        extent((arranged.fan, arranged.others), &shapes, Labels::Bare);
                    let fits = PADDING.mul_add(2., used_width) <= stage.0
                        && PADDING.mul_add(2., used_height) <= stage.1;
                    assert!(fits || !always, "{stage:?} {arranged:?}");
                    assert_eq!(fits, arranged.room == Room::Fits, "{stage:?} {arranged:?}");
                }
            }
        }
    }
}
