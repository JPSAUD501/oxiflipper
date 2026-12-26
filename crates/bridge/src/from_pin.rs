// SPDX-License-Identifier: GPL-3.0-only

use embassy_time::{Duration, with_timeout};
use oxiflipper_usb::{Driver, Writer};

use crate::{Came, Hears, Tally};

/// How long the computer may take for a packet. The port keeps what comes meanwhile, as far as it has room. After that
/// nobody listens there, and what comes is lost at once until somebody does, so that a person sees it.
const PATIENCE: Duration = Duration::from_secs(1);

/// One less than a whole packet, so that the computer gets it without an empty one after it.
const PACKET: usize = 63;

pub(crate) struct FromPin<'t> {
    tally: &'t Tally,
    /// What the computer did not get yet.
    packet: [u8; PACKET],
    count: usize,
    is_ignored: bool,
}

impl<'t> FromPin<'t> {
    pub const fn new(tally: &'t Tally) -> Self {
        Self { tally, packet: [0; _], count: 0, is_ignored: false }
    }

    /// When it was dropped anywhere, it goes on with the same byte.
    pub async fn pass<'d, D: Driver<'d>>(&mut self, hears: &mut impl Hears, writer: &mut Writer<'d, D>) -> ! {
        loop {
            while self.count == 0 {
                match hears.hear(&mut self.packet).await {
                    Came::Bytes(count) => self.count = count,
                    Came::Lost(count) => self.tally.lost_from_pin(count),
                    Came::Quiet => {}
                }
            }
            let patience = if self.is_ignored { Duration::MIN } else { PATIENCE };
            let bytes = self.packet.get(..self.count).unwrap_or(&self.packet);
            self.is_ignored = !matches!(with_timeout(patience, writer.write(bytes)).await, Ok(Ok(())));
            let count = core::mem::take(&mut self.count) as u32;
            if self.is_ignored {
                self.tally.lost_from_pin(count);
            } else {
                self.tally.reached_computer(count);
            }
        }
    }
}

impl Drop for FromPin<'_> {
    fn drop(&mut self) {
        self.tally.lost_from_pin(self.count as u32);
    }
}
