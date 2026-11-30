//! Device links: the one way a driver's packets reach a device, held to the driver's pacing.
//!
//! A [`Link`] moves one packet; [`Paced`] wraps it so that every frame waits out the driver's
//! frame period and every packet its minimum gap, whoever calls it.

use aurion_core::{HidId, Pacing};

use crate::pacing::Pacer;
use crate::{HidError, HidInfo};

/// A connection to one device that takes one packet at a time.
pub trait Link {
    /// One transfer: a HID report or an SMBus write.
    type Packet;
    /// Why a transfer failed; the device may be gone.
    type Error;

    /// Sends `packet` once, now.
    ///
    /// # Errors
    ///
    /// The link's error when the transfer fails or does not finish in time.
    fn send(&mut self, packet: &Self::Packet) -> Result<(), Self::Error>;
}

/// A link held to a driver's [`Pacing`]: frames at most its rate apart, packets at least its
/// gap apart.
#[derive(Debug)]
pub struct Paced<L> {
    /// The device.
    link: L,
    /// Holds frame starts a frame period apart.
    frames: Pacer,
    /// Holds packets the minimum gap apart.
    packets: Pacer,
}

impl<L: Link> Paced<L> {
    /// Returns `link` held to `pacing`.
    #[must_use]
    pub fn new(link: L, pacing: Pacing) -> Self {
        Self {
            link,
            frames: Pacer::new(pacing.max_rate.period()),
            packets: Pacer::new(pacing.min_gap),
        }
    }

    /// Sends `packets` as one frame, in order: waits until a frame period has passed since the
    /// last frame started, then sends each packet once its gap has passed. Stops at the first
    /// failure; nothing is retried.
    ///
    /// # Errors
    ///
    /// The link's error for the first packet that failed.
    pub fn send_frame(&mut self, packets: &[L::Packet]) -> Result<(), L::Error> {
        self.frames.wait();
        for packet in packets {
            self.packets.wait();
            self.link.send(packet)?;
        }
        Ok(())
    }

    /// Returns the device behind the pacing.
    pub const fn link(&self) -> &L {
        &self.link
    }

    /// Returns the device behind the pacing, for a read; writes go through
    /// [`Paced::send_frame`].
    pub(crate) const fn link_mut(&mut self) -> &mut L {
        &mut self.link
    }
}

/// Lists the HID interfaces that are `id`'s collection, in OS order.
///
/// # Errors
///
/// [`HidError::List`] when the OS cannot list interfaces.
pub fn find_hid(id: HidId) -> Result<Vec<HidInfo>, HidError> {
    let mut found = crate::enumerate()?.devices;
    found.retain(|info| {
        (info.vendor, info.product, info.usage_page, info.usage)
            == (id.vendor, id.product, id.usage_page, id.usage)
    });
    Ok(found)
}

/// The Windows devices as links.
#[cfg(windows)]
mod platform {
    use aurion_core::{HidReport, ReportId, SmbusByteWrite};

    use super::{Link, Paced};
    use crate::{AdlI2c, GpuError, HidDevice, HidError};

    impl Link for HidDevice {
        type Packet = HidReport;
        type Error = HidError;

        fn send(&mut self, packet: &HidReport) -> Result<(), HidError> {
            self.write(packet.kind(), packet.bytes())
        }
    }

    impl Link for AdlI2c {
        type Packet = SmbusByteWrite;
        type Error = GpuError;

        fn send(&mut self, packet: &SmbusByteWrite) -> Result<(), GpuError> {
            self.write_byte(*packet)
        }
    }

    impl Paced<HidDevice> {
        /// Reads the feature report `id` the device answers a request with.
        ///
        /// # Errors
        ///
        /// The [`HidError`] of the read.
        pub fn read_feature(&mut self, id: ReportId) -> Result<Vec<u8>, HidError> {
            self.link_mut().read_feature(id)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use aurion_core::Hz;

    use super::*;
    use crate::pacing::Stopwatch;

    /// A link that records when each packet came, from one stopwatch.
    struct Clocked {
        /// The stopwatch every time is read from.
        start: Stopwatch,
        /// Each packet with when it came.
        sent: Vec<(u8, Duration)>,
    }

    impl Link for Clocked {
        type Packet = u8;
        type Error = ();

        fn send(&mut self, packet: &u8) -> Result<(), ()> {
            self.sent.push((*packet, self.start.elapsed()));
            if *packet == 0xFF { Err(()) } else { Ok(()) }
        }
    }

    /// Checks the pacing: packets a gap apart within a frame, frames a period apart, and a
    /// failed packet ends its frame.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn frames_and_packets_keep_their_pacing() {
        let pacing = Pacing {
            max_rate: Hz::clamped(20),
            min_gap: Duration::from_millis(5),
        };
        let link = Clocked {
            start: Stopwatch::start(),
            sent: Vec::new(),
        };
        let mut paced = Paced::new(link, pacing);
        paced.send_frame(&[1, 2, 3]).unwrap();
        paced.send_frame(&[4]).unwrap();
        assert_eq!(paced.send_frame(&[5, 0xFF, 6]), Err(()));
        let sent = &paced.link().sent;
        let order: Vec<u8> = sent.iter().map(|(packet, _)| *packet).collect();
        assert_eq!(order, [1, 2, 3, 4, 5, 0xFF]);
        let apart =
            |later: usize, earlier: usize| sent[later].1.checked_sub(sent[earlier].1).unwrap();
        assert!(apart(1, 0) >= Duration::from_millis(5));
        assert!(apart(2, 1) >= Duration::from_millis(5));
        assert!(apart(3, 0) >= Duration::from_millis(50));
        assert!(apart(4, 3) >= Duration::from_millis(50));
    }
}
