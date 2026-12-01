//! Sample devices standing in for the service until it exists: the owner's own hardware.
//!
//! Everything here is what the service will send over IPC once it runs, and nothing more: the
//! motherboard's strips have no length until the user enters one, and the graphics card, which
//! Aurion has no support for yet, has no lighting. The titlebar says the devices are samples.

use aurion_core::{EffectKind, EffectParams, ProductId, Rgb8, VendorId};
use aurion_proto::{
    Control, Device, DeviceId, DeviceKind, DeviceList, FanCount, Hardware, LedCount, Lighting,
    ProtoError, Reach, StripLength, Topology, Unit, Zone,
};

/// Fans on each port of the sample Lian Li hub.
const HUB_FANS_PER_PORT: u8 = 3;
/// Ports on the Lian Li UNI HUB SL-Infinity (`lianli_ene6k77::PORTS`).
const HUB_PORTS: u8 = 4;
/// LEDs on an SL-Infinity fan's inner ring (`lianli_ene6k77::INNER_LEDS`).
const FAN_INNER_LEDS: LedCount = LedCount::clamped(8);
/// LEDs on an SL-Infinity fan's outer ring (`lianli_ene6k77::OUTER_LEDS`).
const FAN_OUTER_LEDS: LedCount = LedCount::clamped(12);
/// ARGB headers on the Gigabyte X870E AORUS ELITE that the owner's board exposes.
const BOARD_HEADERS: u8 = 3;
/// The most LEDs one IT5711 ARGB header drives: the top LED-count bucket in
/// `docs/protocols/gigabyte-it5711.md` (`CC 34`, bucket 4 = up to 1024).
const HEADER_MAX_LEDS: LedCount = LedCount::clamped(1024);

/// Returns the sample device list: a fan hub, a motherboard and a graphics card.
///
/// # Errors
///
/// [`ProtoError::DuplicateDevice`] if two sample devices were given one id, a bug here.
pub(crate) fn devices() -> Result<DeviceList, ProtoError> {
    DeviceList::new(vec![fan_hub(), motherboard(), graphics_card()])
}

/// The colour the sample devices start in: `#FF7A00`.
const SAMPLE_COLOUR: Rgb8 = Rgb8::new(255, 122, 0);

/// Returns `effect` with its defaults in [`SAMPLE_COLOUR`].
fn sample_lighting(effect: EffectKind) -> Lighting {
    Lighting {
        params: EffectParams {
            colour: SAMPLE_COLOUR,
            ..EffectParams::for_effect(effect)
        },
        ..Lighting::of(effect)
    }
}

/// Returns the Lian Li hub: four ports of three chained fans, all turning a rainbow.
fn fan_hub() -> Device {
    let topology = Topology::Fans {
        fans: FanCount::clamped(HUB_FANS_PER_PORT),
        inner: FAN_INNER_LEDS,
        outer: FAN_OUTER_LEDS,
    };
    (1..=HUB_PORTS).fold(
        Device::new(
            DeviceId::new(1),
            "UNI HUB SL-Infinity".to_owned(),
            "Lian Li".to_owned(),
            DeviceKind::FanHub,
            Control::Driven(sample_lighting(EffectKind::Rainbow)),
        )
        .with_reach(Reach::OneColourPer(Unit::Port))
        .with_hardware(Hardware {
            controller: "ENE 6K77".to_owned(),
            vendor: VendorId(0x0CF2),
            product: ProductId(0xA102),
        }),
        |device, port| device.with_zone(Zone::new(format!("Port {port}"), topology)),
    )
}

/// Returns the Gigabyte board: three ARGB headers whose strips the user has not counted yet.
fn motherboard() -> Device {
    (1..=BOARD_HEADERS).fold(
        Device::new(
            DeviceId::new(2),
            "X870E AORUS ELITE".to_owned(),
            "Gigabyte".to_owned(),
            DeviceKind::Motherboard,
            Control::Driven(sample_lighting(EffectKind::Wave)),
        )
        .with_reach(Reach::OneColourPer(Unit::Header))
        .with_hardware(Hardware {
            controller: "ITE IT5711".to_owned(),
            vendor: VendorId(0x048D),
            product: ProductId(0x5711),
        }),
        |device, header| {
            device.with_zone(
                Zone::new(
                    format!("Header {header}"),
                    Topology::Strip(StripLength::unset(HEADER_MAX_LEDS)),
                )
                .with_label(format!("D_LED{header}")),
            )
        },
    )
}

/// Returns the Sapphire card: one light Aurion can see but not drive yet. It sits on PCI
/// Express, not USB, so it has no USB identity.
fn graphics_card() -> Device {
    Device::new(
        DeviceId::new(3),
        "NITRO+ RX 9070 XT".to_owned(),
        "Sapphire".to_owned(),
        DeviceKind::Graphics,
        Control::Unsupported,
    )
    .with_reach(Reach::OneColourPer(Unit::Card))
    .with_zone(Zone::new("Card".to_owned(), Topology::Single))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurion_proto::Status;

    /// Checks the sample devices against the owner's hardware.
    ///
    /// Four ports of three fans with 8 + 12 LEDs, three uncounted headers, and one unsupported
    /// light; each showing one colour per port, header or card, as the real devices do.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn samples_match_the_owner_hardware() {
        let list = devices().unwrap();
        let hub = list.get(DeviceId::new(1)).unwrap();
        assert_eq!(hub.zones().len(), 4);
        assert_eq!(hub.led_count(), Some(240));
        assert_eq!(hub.status(), Status::Ready);
        assert_eq!(hub.reach, Reach::OneColourPer(Unit::Port));
        let board = list.get(DeviceId::new(2)).unwrap();
        assert_eq!(board.zones().len(), 3);
        assert_eq!(board.led_count(), None);
        assert_eq!(board.status(), Status::NeedsSetup);
        assert_eq!(board.zones()[2].label(), Some("D_LED3"));
        assert_eq!(board.reach, Reach::OneColourPer(Unit::Header));
        let card = list.get(DeviceId::new(3)).unwrap();
        assert_eq!(card.status(), Status::Unsupported);
        assert_eq!(card.led_count(), Some(1));
        assert_eq!(card.reach, Reach::OneColourPer(Unit::Card));
    }
}
