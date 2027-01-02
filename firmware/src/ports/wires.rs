// SPDX-License-Identifier: GPL-3.0-only

//! I2C on the header.

use core::task::{Context, Poll};

use embassy_stm32::i2c::{Address, Error};
use embassy_time::Duration;
use embedded_hal::i2c::Operation;
use oxiflipper_ports::{NoAnswer, Taken, Wires};

use crate::header::{
    owner::{Ask, Parts, Place},
    serial::Which,
    wires::{Chips, NoBus},
};

/// The bus with its pins, which are those of the low-power serial port.
const PARTS: Parts = Which::Lpuart.parts().without(Parts::LPUART).and(Parts::I2C);
/// For whoever wants the pins meanwhile.
const NAME: &str = "I2C";

const HERTZ: u32 = 100_000;
/// For one talk. The longest one takes 47 ms when no chip holds the clock.
const PATIENCE: Duration = Duration::from_millis(100);

/// The two wires, for a job. When somebody takes them away, what is on them has no answer, and what comes next waits until
/// they are free again. Dropped or at rest it lets go of them in the middle of a byte too, and whoever takes them next
/// gives a chip that still waits for the rest of it the clocks that it needs.
#[derive(Default)]
pub struct TwoWires {
    /// Dropped first, so that the bus is off before its pins let go.
    chips: Option<Chips<'static>>,
    place: Option<Place>,
}

impl Wires for TwoWires {
    fn take(&mut self, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        let wish = Ask::new(NAME, PARTS).taking_over(takes_over).lend()?;
        self.place = Some(Place::new(wish, NAME, PARTS));
        Ok(())
    }

    fn poll_talk(
        &mut self,
        cx: &mut Context<'_>,
        address: u8,
        gives: &[u8],
        into: &mut [u8],
    ) -> Poll<Result<(), NoAnswer>> {
        let Some(place) = &mut self.place else { return Poll::Ready(Err(NoAnswer::Nobody)) };
        let Some(loan) = place.look(Some(cx.waker())) else {
            let was_talking = self.chips.take().is_some_and(|chips| chips.is_talking());
            return if was_talking { Poll::Ready(Err(NoAnswer::Nobody)) } else { Poll::Pending };
        };
        if self.chips.is_none() {
            self.chips = Some(Chips::new(loan, HERTZ).map_err(no_bus)?);
        }
        let Some(chips) = &mut self.chips else { return Poll::Pending };
        let is_read = !into.is_empty();
        let mut steps = [Operation::Write(gives), Operation::Read(into)];
        let steps = match (gives, is_read) {
            (_, false) => &mut steps[..1],
            ([], true) => &mut steps[1..],
            _ => &mut steps[..],
        };
        let done = core::task::ready!(chips.poll_talk(cx, Address::SevenBit(address), steps, PATIENCE));
        Poll::Ready(match done {
            Ok(()) => Ok(()),
            Err(Error::Nack) => Err(NoAnswer::Nobody),
            // Somebody held a wire for too long, or still does. Opening it again looks at both.
            Err(_) => {
                self.chips = None;
                self.chips = Some(Chips::new(loan, HERTZ).map_err(no_bus)?);
                Err(NoAnswer::Nobody)
            }
        })
    }

    fn rest(&mut self) {
        (self.chips, self.place) = (None, None);
    }
}

fn no_bus(why: NoBus) -> NoAnswer {
    match why {
        NoBus::Low(_) => NoAnswer::LinesLow,
        NoBus::Refused(_) => NoAnswer::Nobody,
    }
}
