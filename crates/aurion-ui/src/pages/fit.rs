//! The stage's arrangement: how big the fans are and where the devices that are not hubs go,
//! so everything fits the stage's real size. Pure: sizes in, sizes out.

/// The gap between the stage's columns, and between the hubs and the other devices.
pub(crate) const COLUMN_GAP: f32 = 32.;
/// The gap between fans in a column, and between the other devices.
pub(crate) const FAN_GAP: f32 = 16.;
/// The padding around the stage's drawing.
pub(crate) const PADDING: f32 = 32.;
/// The padding inside a port column's selection outline.
pub(crate) const COLUMN_PADDING: f32 = 8.;
/// The width of a port column's selection outline, on each side.
const OUTLINE: f32 = 1.;
/// The room a port label takes under its column: an 8 px gap and a 16 px line.
const LABEL: f32 = 24.;
/// The fans a port column is drawn for.
const FANS_PER_PORT: f32 = 3.;
/// The smallest and largest a fan is drawn.
pub(crate) const FAN_RANGE: (f32, f32) = (48., 120.);
/// The smallest fan worth keeping the side column for; below it the others move under.
const SIDE_FAN_MIN: f32 = 72.;
/// The motherboard's block in the side column.
pub(crate) const BOARD: (f32, f32) = (120., 230.);
/// The motherboard's block under the hubs.
pub(crate) const BOARD_WIDE: (f32, f32) = (230., 64.);
/// The graphics card's block.
pub(crate) const CARD: (f32, f32) = (300., 64.);

/// Where the devices that are not hubs go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Others {
    /// None to place.
    Absent,
    /// In a column at the hubs' side.
    Beside,
    /// In a row under the hubs.
    Row,
    /// In a column under the hubs, when a row is too wide.
    Column,
}

/// The arrangement: the fan size in whole pixels, and where the others go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    /// The fan size.
    pub(crate) fan: f32,
    /// Where the others go.
    pub(crate) others: Others,
}

impl Fit {
    /// Returns the motherboard block's size in this arrangement.
    pub(crate) const fn board(self) -> (f32, f32) {
        match self.others {
            Others::Beside => BOARD,
            Others::Absent | Others::Row | Others::Column => BOARD_WIDE,
        }
    }
}

/// Returns the size of `ports` port columns of fans `fan` across.
fn hubs(fan: f32, ports: f32) -> (f32, f32) {
    let column = (COLUMN_PADDING + OUTLINE).mul_add(2., fan);
    let width = COLUMN_GAP.mul_add((ports - 1.).max(0.), column * ports);
    let height = FAN_GAP.mul_add(
        FANS_PER_PORT - 1.,
        (COLUMN_PADDING + OUTLINE).mul_add(2., fan.mul_add(FANS_PER_PORT, LABEL)),
    );
    (width, height)
}

/// Returns the size of the other devices placed as `others`.
fn others_size(others: Others) -> (f32, f32) {
    match others {
        Others::Absent => (0., 0.),
        Others::Beside => (BOARD.0.max(CARD.0), BOARD.1 + FAN_GAP + CARD.1),
        Others::Row => (BOARD_WIDE.0 + FAN_GAP + CARD.0, BOARD_WIDE.1.max(CARD.1)),
        Others::Column => (BOARD_WIDE.0.max(CARD.0), BOARD_WIDE.1 + FAN_GAP + CARD.1),
    }
}

/// Returns `ports` as a float; a count past `u16` is taken as `u16::MAX`.
fn count(ports: usize) -> f32 {
    f32::from(u16::try_from(ports).unwrap_or(u16::MAX))
}

/// Returns the largest fan, in whole pixels within [`FAN_RANGE`], at which `ports` port columns
/// with the others placed as `others` fit `inner`.
fn largest_fan(inner: (f32, f32), ports: usize, others: Others) -> f32 {
    let ports = count(ports.max(1));
    let (other_width, other_height) = others_size(others);
    let (room_width, room_height) = match others {
        Others::Absent => inner,
        Others::Beside => (inner.0 - other_width - COLUMN_GAP, inner.1),
        Others::Row | Others::Column => (inner.0, inner.1 - other_height - COLUMN_GAP),
    };
    let (fixed_width, fixed_height) = hubs(0., ports);
    let by_width = (room_width - fixed_width) / ports;
    let by_height = (room_height - fixed_height) / FANS_PER_PORT;
    by_width
        .min(by_height)
        .clamp(FAN_RANGE.0, FAN_RANGE.1)
        .floor()
}

/// Returns the arrangement for a stage `width` by `height` holding `ports` port columns and
/// `devices` other devices.
///
/// The others go at the side while the fans stay at least [`SIDE_FAN_MIN`], else in a row
/// under the hubs when it fits, else in a column under them.
pub(crate) fn fit((width, height): (f32, f32), ports: usize, devices: usize) -> Fit {
    let inner = (PADDING.mul_add(-2., width), PADDING.mul_add(-2., height));
    let at = |others| Fit {
        fan: largest_fan(inner, ports, others),
        others,
    };
    if devices == 0 {
        return at(Others::Absent);
    }
    let beside = at(Others::Beside);
    if beside.fan >= SIDE_FAN_MIN && others_size(Others::Beside).1 <= inner.1 {
        return beside;
    }
    if others_size(Others::Row).0 <= inner.0 {
        return at(Others::Row);
    }
    at(Others::Column)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the size everything takes: `ports` port columns and the others as `fit` places
    /// them, without the stage's padding.
    fn extent(fit: Fit, ports: usize) -> (f32, f32) {
        let (hub_width, hub_height) = hubs(fit.fan, count(ports));
        let (other_width, other_height) = others_size(fit.others);
        match fit.others {
            Others::Absent => (hub_width, hub_height),
            Others::Beside => (
                hub_width + COLUMN_GAP + other_width,
                hub_height.max(other_height),
            ),
            Others::Row | Others::Column => (
                hub_width.max(other_width),
                hub_height + COLUMN_GAP + other_height,
            ),
        }
    }

    /// Returns whether everything `fit` places fits a stage `width` by `height`.
    fn fits(fit: Fit, ports: usize, (width, height): (f32, f32)) -> bool {
        let (used_width, used_height) = extent(fit, ports);
        PADDING.mul_add(2., used_width) <= width && PADDING.mul_add(2., used_height) <= height
    }

    /// Checks written-out arrangements of 4 ports and 2 other devices.
    ///
    /// 640 by 600 puts the others in a row under 102 px fans; a wide stage keeps them beside
    /// at the largest fan; the minimum window's stage stacks them under 61 px fans; and a lone
    /// hub takes the whole stage.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn arrangements_fit_their_stage() {
        let small = fit((640., 600.), 4, 2);
        assert_eq!(
            small,
            Fit {
                fan: 102.,
                others: Others::Row
            }
        );
        assert_eq!(extent(small, 4), (576., 476.));
        assert!(fits(small, 4, (640., 600.)));
        let wide = fit((1600., 1000.), 4, 2);
        assert_eq!(
            wide,
            Fit {
                fan: 120.,
                others: Others::Beside
            }
        );
        assert_eq!(extent(wide, 4), (980., 434.));
        let narrow = fit((478., 542.), 4, 2);
        assert_eq!(
            narrow,
            Fit {
                fan: 61.,
                others: Others::Column
            }
        );
        assert_eq!(extent(narrow, 4), (412., 433.));
        assert!(fits(narrow, 4, (478., 542.)));
        let alone = fit((640., 600.), 4, 0);
        assert_eq!(
            alone,
            Fit {
                fan: 102.,
                others: Others::Absent
            }
        );
        assert_eq!(extent(alone, 4), (576., 380.));
    }

    /// Checks that every arrangement fits each stage from the minimum window's up, whenever
    /// the smallest fans fit at all.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn nothing_overflows_from_the_minimum_up() {
        for width in (460..=1700).step_by(37) {
            for height in (520..=1100).step_by(41) {
                let stage = (
                    f32::from(u16::try_from(width).unwrap()),
                    f32::from(u16::try_from(height).unwrap()),
                );
                let fit = fit(stage, 4, 2);
                assert!(fits(fit, 4, stage), "{stage:?} {fit:?}");
            }
        }
    }
}
