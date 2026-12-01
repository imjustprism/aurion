//! The component kit: every control the views draw, one module per component.
//!
//! Each component is styled only from the active palette ([`crate::palette::pal`]) and the
//! size, radius and spacing constants in [`crate::theme`]; the views compose these and draw no
//! control of their own. Hover, focus and selection brighten a control's icon and text over
//! [`crate::fade::COLOUR_FADE`] through [`ink`]; keyboard focus adds a 1 px outline in the
//! strong border colour, and nothing else changes.

pub(crate) mod badge;
pub(crate) mod button;
pub(crate) mod empty;
pub(crate) mod gallery;
pub(crate) mod icon_button;
pub(crate) mod ink;
pub(crate) mod input;
pub(crate) mod kbd;
pub(crate) mod menu;
pub(crate) mod popover;
pub(crate) mod ring;
pub(crate) mod row;
pub(crate) mod section;
pub(crate) mod segmented;
pub(crate) mod select;
pub(crate) mod slider;
pub(crate) mod swatch;
pub(crate) mod switch;
pub(crate) mod tooltip;
