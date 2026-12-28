// SPDX-License-Identifier: GPL-3.0-only

//! What radios on one frequency hear of each other. A packet takes its time, only who listens from its start gets it, and
//! two at once are lost for everybody.

use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_chat::REGISTERS;
use oxiflipper_ports::{
    Barred, Clock as _, LONGEST_PACKET, Limits, Packet, Packets, RadioGone, Tuning, Unheard, Untuned, Used,
};
use oxiflipper_pretend::Clock;

#[derive(Clone)]
pub struct Air(Rc<RefCell<Inside>>);

struct Inside {
    clock: Clock,
    sides: Vec<Radio>,
    /// All that went out, with who sent it.
    sent: Vec<(usize, Vec<u8>)>,
    barred: Option<Barred>,
}

#[derive(Default)]
struct Radio {
    listens_at: Option<u32>,
    sends_until: Option<u64>,
    /// What is on its way in, until when, and whether it is whole.
    coming: Option<(u64, Vec<u8>, bool)>,
    is_gone: bool,
}

/// One of the radios.
pub struct Side {
    air: Air,
    pub number: usize,
}

impl Air {
    pub fn new(clock: &Clock) -> Self {
        Self(Rc::new(RefCell::new(Inside { clock: clock.clone(), sides: Vec::new(), sent: Vec::new(), barred: None })))
    }

    pub fn side(&self) -> Side {
        let mut air = self.0.borrow_mut();
        air.sides.push(Radio::default());
        Side { air: self.clone(), number: air.sides.len() - 1 }
    }

    pub fn clock(&self) -> Clock {
        self.0.borrow().clock.clone()
    }

    /// Nobody may send from here on, or everybody.
    pub fn bar(&self, barred: Option<Barred>) {
        self.0.borrow_mut().barred = barred;
    }

    pub fn barred(&self) -> Option<Barred> {
        self.0.borrow().barred
    }

    /// The radio does not answer any more.
    pub fn lose(&self, number: usize) {
        self.0.borrow_mut().sides[number].is_gone = true;
    }

    pub fn sent(&self, number: usize) -> usize {
        self.0.borrow().sent.iter().filter(|(from, _)| *from == number).count()
    }

    pub fn packets(&self) -> Vec<Vec<u8>> {
        self.0.borrow().sent.iter().map(|(_, packet)| packet.clone()).collect()
    }

    pub fn is_busy(&self) -> bool {
        let air = self.0.borrow();
        air.sides.iter().any(|side| side.sends_until.is_some_and(|until| until > air.clock.time()))
    }
}

impl Side {
    /// The chip is asked every millisecond.
    fn look_again(&self, cx: &mut Context<'_>) {
        let clock = self.air.clock();
        let _ = clock.poll_until(cx, clock.time() + 1);
    }
}

impl Packets for Side {
    fn listen(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        assert_eq!(to.registers, REGISTERS);
        let radio = &mut self.air.0.borrow_mut().sides[self.number];
        if radio.is_gone {
            return Err(Untuned::NoRadio);
        }
        *radio = Radio { listens_at: Some(to.hertz), ..Radio::default() };
        Ok(Used::Inside)
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8; LONGEST_PACKET]) -> Poll<Result<Packet, RadioGone>> {
        self.look_again(cx);
        let now = self.air.clock().time();
        let radio = &mut self.air.0.borrow_mut().sides[self.number];
        if radio.is_gone {
            return Poll::Ready(Err(RadioGone));
        }
        let Some((_, packet, is_whole)) = radio.coming.take_if(|(until, ..)| *until <= now) else {
            return Poll::Pending;
        };
        if !is_whole {
            return Poll::Pending;
        }
        into[..packet.len()].copy_from_slice(&packet);
        Poll::Ready(Ok(Packet { length: packet.len(), strength: -400, quality: 0 }))
    }

    fn is_hearing(&mut self) -> bool {
        self.air.0.borrow().sides[self.number].coming.is_some()
    }

    fn send(&mut self, bytes: &[u8], _: Limits) -> Result<(), Unheard> {
        let air = &mut *self.air.0.borrow_mut();
        if let Some(barred) = air.barred {
            return Err(Unheard::Barred(barred));
        }
        // With the preamble, the sync word, the length and the checksum, at 9.99 kBaud.
        let until = air.clock.time() + (bytes.len() as u64 + 9) * 8 / 10 + 2;
        air.sent.push((self.number, bytes.to_vec()));
        for (number, radio) in air.sides.iter_mut().enumerate() {
            if number == self.number {
                *radio = Radio { sends_until: Some(until), ..Radio::default() };
            } else if let Some((end, _, is_whole)) = &mut radio.coming {
                (*end, *is_whole) = (until.max(*end), false);
            } else if radio.listens_at.is_some() {
                radio.coming = Some((until, bytes.to_vec(), true));
            }
        }
        Ok(())
    }

    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), RadioGone>> {
        self.look_again(cx);
        let now = self.air.clock().time();
        let is_gone = self.air.0.borrow().sides[self.number].sends_until.is_none_or(|until| until <= now);
        if is_gone { Poll::Ready(Ok(())) } else { Poll::Pending }
    }

    fn rest(&mut self) {
        let radio = &mut self.air.0.borrow_mut().sides[self.number];
        *radio = Radio { is_gone: radio.is_gone, ..Radio::default() };
    }
}
