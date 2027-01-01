// SPDX-License-Identifier: GPL-3.0-only

use std::collections::VecDeque;
use std::task::{Context, Poll};

use oxiflipper_cc1101::{self as cc1101, Station};
use oxiflipper_ports::{
    self as ports, Clock as _, LONGEST_PACKET, Limits, Packet, Radio as _, RadioGone, Tuning, Unheard, Untuned, Used,
    WakerSlot,
};

use crate::Radio;

/// The packets that others send, and those that the radio does.
#[derive(Default)]
pub(crate) struct Air {
    is_listening: bool,
    waiting: VecDeque<Vec<u8>>,
    taker: WakerSlot,
    sent: Vec<Vec<u8>>,
    /// When the one that it sends is out, in milliseconds.
    ends_at: Option<u64>,
}

impl Radio {
    /// Somebody sends a packet. Nobody hears it unless the radio listens for packets.
    pub fn give_packet(&self, bytes: &[u8]) {
        assert!((1..=LONGEST_PACKET).contains(&bytes.len()), "no chip sends that");
        let mut air = self.air.borrow_mut();
        if air.is_listening {
            air.waiting.push_back(bytes.into());
            air.taker.wake();
        }
    }

    /// The packets that it sent, also the one that is on its way.
    pub fn packets(&self) -> Vec<Vec<u8>> {
        self.air.borrow().sent.clone()
    }

    pub fn hears_packets(&self) -> bool {
        self.air.borrow().is_listening
    }
}

impl ports::Packets for Radio {
    fn listen(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        ports::Packets::rest(self);
        let used = self.go_to(Station::<cc1101::Packets>::of(to), to.from)?;
        self.air.borrow_mut().is_listening = true;
        Ok(used)
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8; LONGEST_PACKET]) -> Poll<Result<Packet, RadioGone>> {
        let mut air = self.air.borrow_mut();
        assert!(air.is_listening, "nobody told it to listen");
        let Some(bytes) = air.waiting.pop_front() else {
            air.taker.register(cx.waker());
            return Poll::Pending;
        };
        into[..bytes.len()].copy_from_slice(&bytes);
        Poll::Ready(Ok(Packet { length: bytes.len(), strength: -500, quality: 0 }))
    }

    fn is_hearing(&mut self) -> bool {
        !self.air.borrow().waiting.is_empty()
    }

    fn send(&mut self, bytes: &[u8], limits: Limits) -> Result<(), Unheard> {
        self.may_send(self.frequency().unwrap_or_default(), limits).map_err(Unheard::Barred)?;
        if !(1..=LONGEST_PACKET).contains(&bytes.len()) {
            return Err(Unheard::Length);
        }
        let now = self.clock.now();
        let mut air = self.air.borrow_mut();
        air.is_listening = false;
        air.sent.push(bytes.into());
        // At 10 kbit/s, with what the chip puts around it.
        air.ends_at = Some(now + (bytes.len() as u64 + 15) * 8 / 10);
        Ok(())
    }

    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), RadioGone>> {
        let ends_at = self.air.borrow().ends_at.unwrap_or_default();
        self.clock.poll_until(cx, ends_at).map(|()| {
            self.air.borrow_mut().ends_at = None;
            Ok(())
        })
    }

    fn rest(&mut self) {
        let mut air = self.air.borrow_mut();
        (air.is_listening, air.ends_at) = (false, None);
        air.waiting.clear();
    }
}
