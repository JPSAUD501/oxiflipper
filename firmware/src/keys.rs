// SPDX-License-Identifier: GPL-3.0-only

use core::{future::poll_fn, task::Poll};

use embassy_stm32::{
    Peri,
    gpio::{Input, Pin, Pull},
    interrupt::typelevel::{Handler, Interrupt},
    pac::EXTI,
    peripherals::*,
};
use embassy_sync::waitqueue::AtomicWaker;
use oxiflipper_parts::keys::Closed;

use crate::{
    header::edges::{Edges, listen, open},
    turns::close,
};

pub struct Wires {
    pub up: Peri<'static, PB10>,
    pub down: Peri<'static, PC6>,
    pub left: Peri<'static, PB11>,
    pub right: Peri<'static, PB12>,
    pub ok: Peri<'static, PH3>,
    pub back: Peri<'static, PC13>,
}

/// The lines of these pins. None of them is one of the header's.
const LINES: [usize; 6] = [10, 6, 11, 12, 3, 13];
const BITS: u32 = 1 << 10 | 1 << 6 | 1 << 11 | 1 << 12 | 1 << 3 | 1 << 13;

static WAITS: AtomicWaker = AtomicWaker::new();

/// The handler of the lines of this interrupt that are of keys. Whoever waits looks at all of them, so the first one closes
/// the others too, and a contact that bounces is told once.
pub struct Pressed;

impl<I: Interrupt> Handler<I> for Pressed {
    unsafe fn on_interrupt() {
        if EXTI.pr(0).read().0 & EXTI.cpu(0).imr(0).read().0 & BITS != 0 {
            close(LINES);
            WAITS.wake();
        }
    }
}

pub struct Keys {
    /// Each one with whether its pin is high while it is pressed.
    contacts: [(Input<'static>, bool); 6],
}

fn contact(pin: Peri<'static, impl Pin>, is_high: bool) -> (Input<'static>, bool) {
    let (pull, edges) = if is_high { (Pull::Down, Edges::Rising) } else { (Pull::Up, Edges::Falling) };
    listen(pin.port(), pin.pin(), edges);
    (Input::new(pin, pull), is_high)
}

impl Keys {
    pub fn new(wires: Wires) -> Self {
        let Wires { up, down, left, right, ok, back } = wires;
        // In the order of `oxiflipper_parts::keys::KEYS`.
        Self {
            contacts: [
                contact(up, false),
                contact(down, false),
                contact(left, false),
                contact(right, false),
                contact(ok, true),
                contact(back, false),
            ],
        }
    }

    pub fn closed(&self) -> Closed {
        let bits = self.contacts.iter().enumerate();
        bits.fold(0, |closed, (index, (input, is_high))| closed | u8::from(input.is_high() == *is_high) << index)
    }

    /// Wakes the chip when any of them closes, or at once when one already is.
    pub async fn close(&mut self) {
        open(BITS);
        poll_fn(|context| {
            WAITS.register(context.waker());
            // The interrupt closed the lines when one of them told something, even if its contact is open again by now.
            let is_told = EXTI.cpu(0).imr(0).read().0 & BITS == 0;
            if is_told || self.closed() != 0 { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
        close(LINES);
    }
}
