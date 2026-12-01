//! Device links: the one way a driver's packets reach a device, held to the driver's pacing.
//!
//! A [`Link`] moves one packet; [`Paced`] wraps it and is the one owner of the device's
//! pacing: a frame is sent only through a [`Turn`], which waits out the driver's frame period,
//! every packet and every read waits the minimum gap, and a packet that asks for a settle is
//! followed by that pause.

use std::time::Duration;

use aurion_core::{HidId, Pacing};

use crate::pacing::{Pacer, settle};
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

    /// Returns how long the device needs after `packet` before it takes the next; none unless
    /// the packet says.
    fn settle_after(_packet: &Self::Packet) -> Duration {
        Duration::ZERO
    }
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

    /// Waits until a frame period has passed since the last frame began, and returns the turn
    /// to send the next frame in.
    pub fn turn(&mut self) -> Turn<'_, L> {
        self.frames.wait();
        Turn { paced: self }
    }

    /// Sends `packets` as one frame in the next turn, as [`Turn::send`] does.
    ///
    /// # Errors
    ///
    /// The link's error for the first packet that failed.
    pub fn send_frame(&mut self, packets: &[L::Packet]) -> Result<(), L::Error> {
        self.turn().send(packets)
    }

    /// Returns the device behind the pacing.
    pub const fn link(&self) -> &L {
        &self.link
    }

    /// Waits the minimum gap, then returns the device for one read; writes go through a
    /// [`Turn`].
    pub(crate) fn paced_read(&mut self) -> &mut L {
        self.packets.wait();
        &mut self.link
    }
}

/// The right to send one frame, given once the frame period has passed.
#[derive(Debug)]
#[must_use = "a turn sends nothing until its frame is given"]
pub struct Turn<'a, L> {
    /// The paced link the turn belongs to.
    paced: &'a mut Paced<L>,
}

impl<L: Link> Turn<'_, L> {
    /// Sends `packets` in order, each once its gap has passed and after any settle the one
    /// before asked for. Stops at the first failure; nothing is retried.
    ///
    /// # Errors
    ///
    /// The link's error for the first packet that failed.
    pub fn send(self, packets: &[L::Packet]) -> Result<(), L::Error> {
        for packet in packets {
            self.paced.packets.wait();
            self.paced.link.send(packet)?;
            let pause = L::settle_after(packet);
            if !pause.is_zero() {
                settle(pause);
            }
        }
        Ok(())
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
    use std::time::Duration;

    use aurion_core::{HidReport, ReportId, SmbusByteRead, SmbusByteWrite};

    use super::{Link, Paced};
    use crate::{AdlI2c, GpuError, HidDevice, HidError};

    impl Link for HidDevice {
        type Packet = HidReport;
        type Error = HidError;

        fn send(&mut self, packet: &HidReport) -> Result<(), HidError> {
            self.write(packet.kind(), packet.bytes())
        }

        fn settle_after(packet: &HidReport) -> Duration {
            packet.settle()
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
        /// Reads the feature report `id` the device answers a request with, once its gap has
        /// passed.
        ///
        /// # Errors
        ///
        /// The [`HidError`] of the read.
        pub fn read_feature(&mut self, id: ReportId) -> Result<Vec<u8>, HidError> {
            self.paced_read().read_feature(id)
        }
    }

    impl Paced<AdlI2c> {
        /// Reads one register, once its gap has passed.
        ///
        /// # Errors
        ///
        /// The [`GpuError`] of the read.
        pub fn read_byte(&mut self, request: SmbusByteRead) -> Result<u8, GpuError> {
            self.paced_read().read_byte(request)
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

        fn settle_after(packet: &u8) -> Duration {
            if *packet == 0x5E {
                Duration::from_millis(40)
            } else {
                Duration::ZERO
            }
        }
    }

    /// Returns a recording link held to `max_rate` and `min_gap`, its clock started now.
    fn clocked(max_rate: Hz, min_gap: Duration) -> Paced<Clocked> {
        let link = Clocked {
            start: Stopwatch::start(),
            sent: Vec::new(),
        };
        Paced::new(link, Pacing { max_rate, min_gap })
    }

    /// Checks that a packet that asks for a settle holds the next packet that long, while
    /// others keep only their gap.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_settle_holds_the_next_packet() {
        let mut paced = clocked(Hz::clamped(1000), Duration::ZERO);
        paced.send_frame(&[1, 0x5E, 2]).unwrap();
        let sent = &paced.link().sent;
        let settled = sent[2].1.checked_sub(sent[1].1).unwrap();
        assert!(settled >= Duration::from_millis(40));
        assert!(sent[1].1.checked_sub(sent[0].1).unwrap() < Duration::from_millis(40));
    }

    /// Checks the pacing: packets a gap apart within a frame, frames a period apart, and a
    /// failed packet ends its frame.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn frames_and_packets_keep_their_pacing() {
        let mut paced = clocked(Hz::clamped(20), Duration::from_millis(5));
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
