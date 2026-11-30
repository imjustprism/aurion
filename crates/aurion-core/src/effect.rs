//! What a lighting effect is, as data: the effects there are, the parameters each one takes
//! with their ranges and defaults, and the lighting a device is asked to show.
//!
//! A view renders the controls of any effect from [`EffectKind::params`] alone. Adding an
//! effect is one [`EffectKind`] variant, its descriptor list here and its function in the
//! engine.

use strum::{IntoStaticStr, VariantArray};

use crate::Rgb8;

/// A brightness as a whole percentage, `0..=100`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Brightness(u8);

impl Brightness {
    /// Full brightness.
    pub const FULL: Self = Self(100);

    /// Returns the brightness `percent`, or `None` when it is above 100.
    #[must_use]
    pub const fn new(percent: u8) -> Option<Self> {
        if percent <= 100 {
            Some(Self(percent))
        } else {
            None
        }
    }

    /// Returns the brightness as a percentage, `0..=100`.
    #[must_use]
    pub const fn percent(self) -> u8 {
        self.0
    }
}

/// Declares a parameter that is a whole number of steps from `MIN` to `MAX`.
macro_rules! steps {
    ($(#[$doc:meta])* $name:ident, $id:expr) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u8);

        impl $name {
            /// The lowest step.
            pub const MIN: u8 = 1;
            /// The highest step.
            pub const MAX: u8 = 10;
            /// The middle step, where most effects start.
            pub const MIDDLE: Self = Self(5);

            /// Returns the parameter at `step`.
            ///
            /// # Errors
            ///
            /// [`ParamError::OutOfRange`] when `step` is below [`Self::MIN`] or above
            /// [`Self::MAX`].
            pub const fn new(step: u8) -> Result<Self, ParamError> {
                if step >= Self::MIN && step <= Self::MAX {
                    Ok(Self(step))
                } else {
                    Err(ParamError::OutOfRange {
                        param: $id,
                        value: step,
                        min: Self::MIN,
                        max: Self::MAX,
                    })
                }
            }

            /// Returns the step, `MIN..=MAX`.
            #[must_use]
            pub const fn get(self) -> u8 {
                self.0
            }
        }
    };
}

steps!(
    /// How fast an effect moves: 1 is a fifth of its base pace, 5 its base pace, 10 twice it.
    Speed,
    ParamId::Speed
);
steps!(
    /// How large an effect's feature is: a band, a tail, a block, how much of the wheel shows.
    Size,
    ParamId::Size
);
steps!(
    /// How many LEDs an effect lights at once, such as how many twinkle.
    Density,
    ParamId::Density
);

/// Which way an effect travels along the LEDs; [`VariantArray::VARIANTS`] lists them in the
/// order a control shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Direction {
    /// From the first LED towards the last, or left to right across the layout.
    Forward,
    /// From the last LED towards the first, or right to left across the layout.
    Backward,
    /// Top to bottom across the layout; along a device, as [`Direction::Forward`].
    Down,
    /// Bottom to top across the layout; along a device, as [`Direction::Backward`].
    Up,
    /// From the top-left corner to the bottom-right across the layout; along a device, as
    /// [`Direction::Forward`].
    DownRight,
    /// From the bottom-left corner to the top-right across the layout; along a device, as
    /// [`Direction::Forward`].
    UpRight,
}

impl Direction {
    /// Returns the direction's name as the user sees it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Forward => "Forward",
            Self::Backward => "Reverse",
            Self::Down => "Down",
            Self::Up => "Up",
            Self::DownRight => "Diagonal down",
            Self::UpRight => "Diagonal up",
        }
    }

    /// Returns the direction an effect run along one device's LEDs takes for this one.
    ///
    /// Forward and Reverse are kept; Down and both diagonals run forward, Up in reverse.
    #[must_use]
    pub const fn along_device(self) -> Self {
        match self {
            Self::Forward | Self::Down | Self::DownRight | Self::UpRight => Self::Forward,
            Self::Backward | Self::Up => Self::Backward,
        }
    }
}

/// What an effect runs along: each device on its own, or the whole layout as one space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum RunAcross {
    /// Along each ring and strip of each device, by LED index.
    EachDevice,
    /// Across the whole layout, by where each LED sits on the Layout page.
    WholeLayout,
}

impl RunAcross {
    /// Returns the choice's name as the user sees it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::EachDevice => "Each device",
            Self::WholeLayout => "Whole layout",
        }
    }
}

/// One parameter an effect can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray)]
pub enum ParamId {
    /// The main colour.
    Colour,
    /// A second colour: the far end of a gradient, the gap of a chase, an aurora's other band.
    Colour2,
    /// How fast it moves.
    Speed,
    /// Which way it travels.
    Direction,
    /// How large its feature is.
    Size,
    /// How many LEDs it lights at once.
    Density,
}

impl ParamId {
    /// Returns the values the parameter takes.
    #[must_use]
    pub const fn range(self) -> ParamRange {
        match self {
            Self::Colour | Self::Colour2 => ParamRange::Colour,
            Self::Direction => ParamRange::Direction,
            Self::Speed | Self::Size | Self::Density => ParamRange::Steps {
                min: Speed::MIN,
                max: Speed::MAX,
            },
        }
    }
}

/// The values a parameter takes, which decides the control that sets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParamRange {
    /// Any colour.
    Colour,
    /// One of the [`Direction`]s.
    Direction,
    /// A whole number of steps from `min` to `max`.
    Steps {
        /// The lowest step.
        min: u8,
        /// The highest step.
        max: u8,
    },
}

/// A parameter's value, of the type its [`ParamId`] takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParamValue {
    /// A colour, for [`ParamId::Colour`] and [`ParamId::Colour2`].
    Colour(Rgb8),
    /// A speed, for [`ParamId::Speed`].
    Speed(Speed),
    /// A direction, for [`ParamId::Direction`].
    Direction(Direction),
    /// A size, for [`ParamId::Size`].
    Size(Size),
    /// A density, for [`ParamId::Density`].
    Density(Density),
}

/// Why a parameter value was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ParamError {
    /// A step outside the parameter's range.
    #[error("{param:?} {value} is outside {min}..={max}")]
    OutOfRange {
        /// The parameter.
        param: ParamId,
        /// The step asked for.
        value: u8,
        /// The lowest step.
        min: u8,
        /// The highest step.
        max: u8,
    },
    /// A value of another type than the parameter takes, such as a colour for the speed.
    #[error("{param:?} does not take {value:?}")]
    WrongKind {
        /// The parameter.
        param: ParamId,
        /// The value given.
        value: ParamValue,
    },
}

/// One parameter of one effect: which it is, what the effect calls it, and where it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ParamSpec {
    /// The parameter.
    pub id: ParamId,
    /// Its name in this effect, such as `Tail` for a comet's size.
    pub label: &'static str,
    /// The value the effect starts with; of the type `id` takes.
    pub default: ParamValue,
}

/// The orange most effects start in: `#FF7A1A`.
const ORANGE: Rgb8 = Rgb8::new(255, 122, 26);
/// The violet a gradient and an aurora end in: `#6E3CFF`.
const VIOLET: Rgb8 = Rgb8::new(110, 60, 255);
/// The green an aurora starts in: `#28FFA0`.
const AURORA_GREEN: Rgb8 = Rgb8::new(40, 255, 160);

/// Returns the descriptor of parameter `id` labelled `label`, starting at `default`.
const fn spec(id: ParamId, label: &'static str, default: ParamValue) -> ParamSpec {
    ParamSpec { id, label, default }
}

/// The main colour, starting orange.
const COLOUR: ParamSpec = spec(ParamId::Colour, "Colour", ParamValue::Colour(ORANGE));
/// The speed, starting at the base pace.
const SPEED: ParamSpec = spec(ParamId::Speed, "Speed", ParamValue::Speed(Speed::MIDDLE));
/// The direction, starting forward.
const DIRECTION: ParamSpec = spec(
    ParamId::Direction,
    "Direction",
    ParamValue::Direction(Direction::Forward),
);

/// Returns the size parameter labelled `label`, starting at `step`.
const fn size(label: &'static str, step: u8) -> ParamSpec {
    spec(ParamId::Size, label, ParamValue::Size(Size(step)))
}

/// [`EffectKind::Solid`]'s parameters.
const SOLID: &[ParamSpec] = &[COLOUR];
/// [`EffectKind::Breathing`]'s parameters.
const BREATHING: &[ParamSpec] = &[COLOUR, SPEED];
/// [`EffectKind::Rainbow`]'s parameters.
const RAINBOW: &[ParamSpec] = &[SPEED, DIRECTION, size("Spread", 5)];
/// [`EffectKind::Wave`]'s parameters.
const WAVE: &[ParamSpec] = &[COLOUR, SPEED, DIRECTION, size("Band", 5)];
/// [`EffectKind::ColourCycle`]'s parameters.
const COLOUR_CYCLE: &[ParamSpec] = &[SPEED];
/// [`EffectKind::Gradient`]'s parameters.
const GRADIENT: &[ParamSpec] = &[
    spec(ParamId::Colour, "From", ParamValue::Colour(ORANGE)),
    spec(ParamId::Colour2, "To", ParamValue::Colour(VIOLET)),
    DIRECTION,
];
/// [`EffectKind::Comet`]'s parameters.
const COMET: &[ParamSpec] = &[COLOUR, SPEED, DIRECTION, size("Tail", 3)];
/// [`EffectKind::Twinkle`]'s parameters.
const TWINKLE: &[ParamSpec] = &[
    COLOUR,
    SPEED,
    spec(
        ParamId::Density,
        "Density",
        ParamValue::Density(Density::MIDDLE),
    ),
];
/// [`EffectKind::Chase`]'s parameters.
const CHASE: &[ParamSpec] = &[
    COLOUR,
    spec(ParamId::Colour2, "Gap", ParamValue::Colour(Rgb8::BLACK)),
    SPEED,
    DIRECTION,
    size("Block", 5),
];
/// [`EffectKind::Aurora`]'s parameters.
const AURORA: &[ParamSpec] = &[
    spec(ParamId::Colour, "Colour", ParamValue::Colour(AURORA_GREEN)),
    spec(ParamId::Colour2, "Second", ParamValue::Colour(VIOLET)),
    SPEED,
    size("Bands", 5),
];

/// A lighting effect a device can be asked to show; [`VariantArray::VARIANTS`] lists them in the
/// order a picker shows them, and its `&'static str` is the word a saved file writes for it,
/// such as `colour_cycle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum EffectKind {
    /// One colour, held.
    Solid,
    /// One colour fading in and out.
    Breathing,
    /// Every hue, spread along the LEDs and turning.
    Rainbow,
    /// One colour with a bright band travelling along the LEDs.
    Wave,
    /// Every LED together, shifting through the hues.
    ColourCycle,
    /// Two colours blended from one end to the other.
    Gradient,
    /// A bright head with a fading tail, running along the LEDs.
    Comet,
    /// Sparkles that light and fade at random-looking places.
    Twinkle,
    /// Blocks of colour stepping along, as on a theatre marquee.
    Chase,
    /// Slow bands of two colours drifting and blending.
    Aurora,
}

impl EffectKind {
    /// Returns the effect's name as the user sees it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Breathing => "Breathing",
            Self::Rainbow => "Rainbow",
            Self::Wave => "Wave",
            Self::ColourCycle => "Colour cycle",
            Self::Gradient => "Gradient",
            Self::Comet => "Comet",
            Self::Twinkle => "Twinkle",
            Self::Chase => "Chase",
            Self::Aurora => "Aurora",
        }
    }

    /// Returns what the effect looks like, in one sentence.
    #[must_use]
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Solid => "One colour that does not move.",
            Self::Breathing => "One colour that fades in and out.",
            Self::Rainbow => "Every colour, spread along the lights and turning.",
            Self::Wave => "A band of colour that travels across the lights.",
            Self::ColourCycle => "All the lights together, shifting through every colour.",
            Self::Gradient => "Two colours blended from one end to the other.",
            Self::Comet => "A bright head with a fading tail that runs along the lights.",
            Self::Twinkle => "Sparkles that light up and fade here and there.",
            Self::Chase => "Blocks of colour that step along, like a marquee.",
            Self::Aurora => "Slow bands of two colours that drift and blend.",
        }
    }

    /// Returns the parameters the effect takes, in the order its controls show.
    #[must_use]
    pub const fn params(self) -> &'static [ParamSpec] {
        match self {
            Self::Solid => SOLID,
            Self::Breathing => BREATHING,
            Self::Rainbow => RAINBOW,
            Self::Wave => WAVE,
            Self::ColourCycle => COLOUR_CYCLE,
            Self::Gradient => GRADIENT,
            Self::Comet => COMET,
            Self::Twinkle => TWINKLE,
            Self::Chase => CHASE,
            Self::Aurora => AURORA,
        }
    }

    /// Returns whether the effect takes parameter `id`.
    #[must_use]
    pub fn uses(self, id: ParamId) -> bool {
        self.params().iter().any(|spec| spec.id == id)
    }

    /// Returns whether the LEDs change over time under this effect.
    #[must_use]
    pub const fn animates(self) -> bool {
        match self {
            Self::Solid | Self::Gradient => false,
            Self::Breathing
            | Self::Rainbow
            | Self::Wave
            | Self::ColourCycle
            | Self::Comet
            | Self::Twinkle
            | Self::Chase
            | Self::Aurora => true,
        }
    }

    /// Returns whether where an LED sits changes its colour, so running across the whole
    /// layout looks different from running along each device.
    #[must_use]
    pub const fn spatial(self) -> bool {
        match self {
            Self::Solid | Self::Breathing | Self::ColourCycle | Self::Twinkle => false,
            Self::Rainbow
            | Self::Wave
            | Self::Gradient
            | Self::Comet
            | Self::Chase
            | Self::Aurora => true,
        }
    }
}

/// The value of every parameter, held whatever the effect, so switching effects keeps what the
/// user chose. Each field's type keeps its own range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EffectParams {
    /// The main colour.
    pub colour: Rgb8,
    /// The second colour.
    pub colour2: Rgb8,
    /// How fast the effect moves.
    pub speed: Speed,
    /// Which way it travels.
    pub direction: Direction,
    /// How large its feature is.
    pub size: Size,
    /// How many LEDs it lights at once.
    pub density: Density,
}

impl EffectParams {
    /// The values before any effect's defaults apply.
    pub const BASE: Self = Self {
        colour: ORANGE,
        colour2: VIOLET,
        speed: Speed::MIDDLE,
        direction: Direction::Forward,
        size: Size::MIDDLE,
        density: Density::MIDDLE,
    };

    /// Returns the values `kind` starts with: its descriptors' defaults over [`Self::BASE`].
    ///
    /// Each descriptor's default has the type its parameter takes, which a test checks, so
    /// none is refused.
    #[must_use]
    pub fn for_effect(kind: EffectKind) -> Self {
        kind.params().iter().fold(Self::BASE, |params, spec| {
            params.with(spec.id, spec.default).unwrap_or(params)
        })
    }

    /// Returns these values moved from effect `from` to effect `to`: what both take is kept,
    /// and what only `to` takes starts at `to`'s default.
    #[must_use]
    pub fn switched(self, from: EffectKind, to: EffectKind) -> Self {
        to.params()
            .iter()
            .filter(|spec| !from.uses(spec.id))
            .fold(self, |params, spec| {
                params.with(spec.id, spec.default).unwrap_or(params)
            })
    }

    /// Returns the value of parameter `id`.
    #[must_use]
    pub const fn get(&self, id: ParamId) -> ParamValue {
        match id {
            ParamId::Colour => ParamValue::Colour(self.colour),
            ParamId::Colour2 => ParamValue::Colour(self.colour2),
            ParamId::Speed => ParamValue::Speed(self.speed),
            ParamId::Direction => ParamValue::Direction(self.direction),
            ParamId::Size => ParamValue::Size(self.size),
            ParamId::Density => ParamValue::Density(self.density),
        }
    }

    /// Returns these values with parameter `id` set to `value`.
    ///
    /// # Errors
    ///
    /// [`ParamError::WrongKind`] when `value` is not of the type `id` takes.
    pub const fn with(mut self, id: ParamId, value: ParamValue) -> Result<Self, ParamError> {
        match (id, value) {
            (ParamId::Colour, ParamValue::Colour(colour)) => self.colour = colour,
            (ParamId::Colour2, ParamValue::Colour(colour)) => self.colour2 = colour,
            (ParamId::Speed, ParamValue::Speed(speed)) => self.speed = speed,
            (ParamId::Direction, ParamValue::Direction(direction)) => self.direction = direction,
            (ParamId::Size, ParamValue::Size(size)) => self.size = size,
            (ParamId::Density, ParamValue::Density(density)) => self.density = density,
            (
                ParamId::Colour
                | ParamId::Colour2
                | ParamId::Speed
                | ParamId::Direction
                | ParamId::Size
                | ParamId::Density,
                ParamValue::Colour(_)
                | ParamValue::Speed(_)
                | ParamValue::Direction(_)
                | ParamValue::Size(_)
                | ParamValue::Density(_),
            ) => return Err(ParamError::WrongKind { param: id, value }),
        }
        Ok(self)
    }
}

/// The lighting a device is asked to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lighting {
    /// The effect.
    pub effect: EffectKind,
    /// Its parameters.
    pub params: EffectParams,
    /// How bright the LEDs are, applied after the effect.
    pub brightness: Brightness,
    /// What the effect runs along.
    pub run: RunAcross,
}

impl Lighting {
    /// Returns `effect` with its default parameters at full brightness, along each device.
    #[must_use]
    pub fn of(effect: EffectKind) -> Self {
        Self {
            effect,
            params: EffectParams::for_effect(effect),
            brightness: Brightness::FULL,
            run: RunAcross::EachDevice,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a brightness above 100 percent is refused and 100 is kept.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn brightness_stops_at_full() {
        assert_eq!(Brightness::new(101), None);
        assert_eq!(Brightness::new(100), Some(Brightness::FULL));
        assert_eq!(Brightness::new(0).map(Brightness::percent), Some(0));
    }

    /// Checks every descriptor: its default has the type its parameter takes, no effect lists
    /// a parameter twice, and its label is set.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn descriptors_are_well_formed() {
        for effect in EffectKind::VARIANTS.iter().copied() {
            let specs = effect.params();
            for (index, spec) in specs.iter().enumerate() {
                assert!(
                    EffectParams::BASE.with(spec.id, spec.default).is_ok(),
                    "{effect:?} {spec:?}"
                );
                assert_ne!(spec.label, "");
                if let ParamValue::Size(size) = spec.default {
                    assert_eq!(Size::new(size.get()), Ok(size));
                }
                assert!(
                    specs
                        .iter()
                        .skip(index + 1)
                        .all(|later| later.id != spec.id)
                );
            }
        }
    }

    /// Checks that an effect starts with its own defaults: a comet's short tail, a chase's
    /// black gap, an aurora's green, and the base values for what it does not take.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn effects_start_with_their_defaults() {
        assert_eq!(
            EffectParams::for_effect(EffectKind::Comet).size,
            Size::new(3).unwrap()
        );
        assert_eq!(
            EffectParams::for_effect(EffectKind::Chase).colour2,
            Rgb8::BLACK
        );
        let aurora = EffectParams::for_effect(EffectKind::Aurora);
        assert_eq!(aurora.colour, Rgb8::new(40, 255, 160));
        assert_eq!(aurora.density, Density::MIDDLE);
        assert!(EffectKind::Wave.uses(ParamId::Size));
        assert!(!EffectKind::Rainbow.uses(ParamId::Colour));
    }

    /// Checks each direction along a device: the ways along a run kept, the ways across the
    /// layout mapped to forward or reverse, and the words files write for the new ones.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn directions_map_along_a_device() {
        let along: Vec<Direction> = Direction::VARIANTS
            .iter()
            .map(|direction| direction.along_device())
            .collect();
        assert_eq!(
            along,
            [
                Direction::Forward,
                Direction::Backward,
                Direction::Forward,
                Direction::Backward,
                Direction::Forward,
                Direction::Forward,
            ]
        );
        assert_eq!(<&str>::from(Direction::DownRight), "down_right");
        assert_eq!(Direction::UpRight.name(), "Diagonal up");
    }

    /// Checks the words saved files write for effects: snake case, one per effect.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn effects_have_one_word_each() {
        assert_eq!(<&str>::from(EffectKind::ColourCycle), "colour_cycle");
        assert_eq!(<&str>::from(EffectKind::Solid), "solid");
        for (index, effect) in EffectKind::VARIANTS.iter().enumerate() {
            for later in EffectKind::VARIANTS.iter().skip(index + 1) {
                assert_ne!(<&str>::from(*effect), <&str>::from(*later));
            }
        }
    }

    /// Checks that switching effects keeps what both take and starts the rest at the new
    /// effect's defaults: a wave's colour and band size stay, a chase's gap starts black.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn switching_keeps_shared_values() {
        let wave = EffectParams {
            colour: Rgb8::new(1, 2, 3),
            colour2: Rgb8::new(4, 5, 6),
            size: Size::new(7).unwrap(),
            ..EffectParams::BASE
        };
        let chase = wave.switched(EffectKind::Wave, EffectKind::Chase);
        assert_eq!(chase.colour, Rgb8::new(1, 2, 3));
        assert_eq!(chase.size, Size::new(7).unwrap());
        assert_eq!(chase.colour2, Rgb8::BLACK);
        let back = chase.switched(EffectKind::Chase, EffectKind::Wave);
        assert_eq!(back.colour2, Rgb8::BLACK);
    }

    /// Checks that a step outside `1..=10` is refused with the parameter and range named, and
    /// both ends are kept.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn steps_outside_the_range_are_refused() {
        assert_eq!(
            Speed::new(0),
            Err(ParamError::OutOfRange {
                param: ParamId::Speed,
                value: 0,
                min: 1,
                max: 10
            })
        );
        assert_eq!(
            Size::new(11).map(Size::get),
            Err(ParamError::OutOfRange {
                param: ParamId::Size,
                value: 11,
                min: 1,
                max: 10
            })
        );
        assert_eq!(Density::new(1).map(Density::get), Ok(1));
        assert_eq!(Density::new(10).map(Density::get), Ok(10));
    }

    /// Checks that a value of the wrong type for its parameter is refused and changes nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_value_of_the_wrong_kind_is_refused() {
        let colour = ParamValue::Colour(Rgb8::new(1, 2, 3));
        assert_eq!(
            EffectParams::BASE.with(ParamId::Speed, colour),
            Err(ParamError::WrongKind {
                param: ParamId::Speed,
                value: colour
            })
        );
        let set = EffectParams::BASE.with(ParamId::Colour2, colour).unwrap();
        assert_eq!(set.colour2, Rgb8::new(1, 2, 3));
        assert_eq!(set.colour, EffectParams::BASE.colour);
        assert_eq!(set.get(ParamId::Colour2), colour);
    }
}
