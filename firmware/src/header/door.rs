// SPDX-License-Identifier: GPL-3.0-only

//! Hears a reader of doors, as the box behind it does. One kind says its codes on two wires, D0 on pin 4 and D1 on pin 2,
//! which is Wiegand. The other kind pretends to be a key on pin 17. Nobody has to say which one is there.
//!
//! The interrupt of a wire takes the time of its fall, so a code is the same however late a task looks at it.

use core::{
    pin::pin,
    task::{Context, Poll},
};

use cortex_m::peripheral::DWT;
use embassy_futures::block_on;
use embassy_stm32::gpio::Pull;
use embassy_time::Timer;
use oxiflipper_header::{Bits, Pin, Unread, Wiegand};
use oxiflipper_ibutton::{Asked, Asking, Host, Rom, Slot};
use oxiflipper_signal::Level;

use super::{
    Header, Parts, Refusal,
    edges::{self, Change, Edges, News, Watch},
    one_wire::Asks,
};

const D0: Pin = Pin::A4;
const D1: Pin = Pin::A7;

/// What the two wires take. The contact is of the bench, so the job brings it.
pub const WIRES: Parts = Parts::pins([D0, D1]).and(Parts::line(4)).and(Parts::line(7)).and(Parts::CHANGES);

/// Beats of the core in a microsecond.
const MICROSECOND: u32 = 64;
/// A rest that is longer than this, in microseconds, is left to the clock of the tasks.
const LONG: u32 = 200;
/// From one question to the contact to the next, in microseconds. Upstream asks as often.
const PAUSE: u32 = 100_000;
/// After this many falls at once the others have a turn, because a wire that is on nothing may never rest.
const AT_ONCE: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    Card(Bits),
    /// It comes again and again while it is there.
    Key(Rom),
    /// Something came on the two wires that is no code.
    NoCard(Unread),
    /// What came from the contact does not have the right check.
    NoKey(Rom),
    /// More than one is on the contact.
    Keys,
}

/// It has the three pins until it is dropped.
pub struct Door<'h> {
    edges: Watch<'h>,
    wiegand: Wiegand,
    contact: Contact<'h>,
}

impl<'h> Door<'h> {
    ///
    /// # Safety
    /// As for [`Watch::new`].
    pub unsafe fn new(header: &Header<'h>, news: &'h News) -> Result<Self, Refusal> {
        // SAFETY: the same.
        let mut edges = unsafe { Watch::new(header, news) }?;
        for wire in [D0, D1] {
            // Many readers hold their wires at 5 V, and a pin of the chip only bears that without a pull (DS11929).
            edges.add(wire, Pull::None, Edges::Falling)?;
        }
        Ok(Self { edges, wiegand: Wiegand::new(), contact: Contact::new(header)? })
    }

    pub fn poll_hear(&mut self, cx: &mut Context<'_>) -> Poll<Said> {
        match self.poll_wires(cx) {
            Poll::Ready(Ok(bits)) => Poll::Ready(Said::Card(bits)),
            Poll::Ready(Err(why)) => Poll::Ready(Said::NoCard(why)),
            Poll::Pending => self.contact.poll(cx),
        }
    }

    fn poll_wires(&mut self, cx: &mut Context<'_>) -> Poll<Result<Bits, Unread>> {
        for _ in 0..AT_ONCE {
            let Poll::Ready(change) = pin!(self.edges.next()).poll(cx) else {
                // All falls until now are told, so a silence is one.
                let now = edges::now();
                if let Some(code) = self.wiegand.quiet(now) {
                    return Poll::Ready(code);
                }
                if let Some(wait) = self.wiegand.wait(now) {
                    wake_after(wait, cx);
                }
                return Poll::Pending;
            };
            match change {
                Change::To { pin, at, .. } => {
                    if let Some(code) = self.wiegand.fell(pin == D1, at) {
                        return Poll::Ready(code);
                    }
                }
                Change::Missed(_) => self.wiegand.missed(edges::now()),
            }
        }
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

/// The contact of a key. Between two slots everybody else has their turn, which 1-Wire does not mind.
struct Contact<'h> {
    wire: Asks<'h>,
    host: Host<Asking>,
    /// When the last slot was over, by the cycle counter, and for how many microseconds nothing may happen after it.
    last: u32,
    rest: u32,
}

impl<'h> Contact<'h> {
    fn new(header: &Header<'h>) -> Result<Self, Refusal> {
        let wire = Asks::new(header, Pin::OneWire)?;
        // The wire needs a moment to rise.
        Ok(Self { wire, host: Host::new(Asking::new()), last: DWT::cycle_count(), rest: LONG })
    }

    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Said> {
        let passed = || DWT::cycle_count().wrapping_sub(self.last) / MICROSECOND;
        let left = self.rest.saturating_sub(passed());
        if left > LONG {
            wake_after(left.into(), cx);
            return Poll::Pending;
        }
        while passed() < self.rest {}

        if let Some(slot) = self.host.slot() {
            let level = self.slot(slot);
            self.host.saw(level);
            (self.last, self.rest) = (DWT::cycle_count(), slot.rest);
        }
        let Some(&asked) = self.host.outcome() else {
            cx.waker().wake_by_ref();
            return Poll::Pending;
        };
        self.host.again();
        self.rest = PAUSE;
        match asked {
            Asked::Nobody => {
                wake_after(PAUSE.into(), cx);
                Poll::Pending
            }
            Asked::One(rom) => Poll::Ready(Said::Key(rom)),
            Asked::Several => Poll::Ready(Said::Keys),
            Asked::Wrong(rom) => Poll::Ready(Said::NoKey(rom)),
        }
    }

    fn slot(&mut self, slot: Slot) -> Level {
        let is_high = if slot.low == 0 {
            // Only a look: whether nobody holds the wire before a reset.
            edges::is_high(Pin::OneWire)
        } else {
            // Without a rest there is nothing in it to wait for. The rest is up to `poll`.
            block_on(self.wire.slot(slot.low, slot.look.unwrap_or(0), 0))
        };
        if is_high { Level::High } else { Level::Low }
    }
}

fn wake_after(micros: u64, cx: &mut Context<'_>) {
    if pin!(Timer::after_micros(micros)).poll(cx).is_ready() {
        cx.waker().wake_by_ref();
    }
}
