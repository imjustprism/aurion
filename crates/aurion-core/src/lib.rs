//! Shared types for Aurion: device ids, colours, HID report kinds, LED places and effects as data.
//!
//! Every value with a domain meaning has its own newtype, so a vendor id can
//! never be passed where a product id or a usage page is expected.

use std::fmt;

pub mod device;
pub mod effect;
pub mod layout;
pub mod place;

pub use device::{CountError, DeviceId, FanCount, FanIndex, Place, Ring, StripLength, Topology};
pub use effect::{
    Brightness, Density, Direction, EffectKind, EffectParams, Lighting, Param, ParamError, ParamId,
    ParamRange, ParamSpec, RunAcross, Size, Speed,
};
pub use place::{Along, DeviceSerial, LedCount, LedIndex, LedPos, Millis, RoomPoint, ZoneSerial};
/// Lists an enum's variants in declaration order, derived so no list is written by hand.
pub use strum::VariantArray;

/// Declares a `Copy` newtype over an unsigned integer that prints as fixed-width hex.
macro_rules! hex_id {
    ($(#[$doc:meta])* $name:ident($inner:ty), $width:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $inner);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{:0width$X}", self.0, width = $width)
            }
        }
    };
}

hex_id!(
    /// A USB vendor id, as the device descriptor reports it.
    VendorId(u16),
    4
);
hex_id!(
    /// A USB product id, as the device descriptor reports it.
    ProductId(u16),
    4
);
hex_id!(
    /// A HID usage page from a top-level collection; vendor pages are `0xFF00` and up.
    UsagePage(u16),
    4
);
hex_id!(
    /// A HID usage within its usage page.
    Usage(u16),
    2
);
hex_id!(
    /// A HID report id: the first byte of every report a device with ids sends or takes.
    ReportId(u8),
    2
);

/// A colour as 8-bit red, green and blue intensities, in that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Rgb8 {
    /// Red intensity, 0 to 255.
    pub r: u8,
    /// Green intensity, 0 to 255.
    pub g: u8,
    /// Blue intensity, 0 to 255.
    pub b: u8,
}

impl Rgb8 {
    /// All channels off.
    pub const BLACK: Self = Self::new(0, 0, 0);

    /// Returns the colour with the given red, green and blue intensities.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Which HID report type carries a packet to the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReportKind {
    /// An output report, sent on the interrupt OUT pipe or as a `SET_REPORT(Output)`.
    Output,
    /// A feature report, sent and read with `SET_REPORT` and `GET_REPORT` on the control pipe.
    Feature,
}

impl fmt::Display for ReportKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Output => "output",
            Self::Feature => "feature",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that ids print as fixed width hex.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn ids_print_as_fixed_width_hex() {
        assert_eq!(VendorId(0x0CF2).to_string(), "0CF2");
        assert_eq!(ProductId(0xA2).to_string(), "00A2");
        assert_eq!(Usage(0x1).to_string(), "01");
        assert_eq!(ReportId(0xE0).to_string(), "E0");
    }
}
