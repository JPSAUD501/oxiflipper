// SPDX-License-Identifier: GPL-3.0-only

//! A reader of doors on the header.

#![allow(dead_code, reason = "no job listens to a door yet")]

use core::task::{Context, Poll, Waker, ready};

use embassy_time::Instant;
use oxiflipper_header::{Parts, Pin};
use oxiflipper_ports::{DoorCode, DoorReader, Taken};

use crate::header::{
    Refusal,
    door::{Door, Said, WIRES},
    owner::{Ask, Brings, Loan, Wish},
    serial::AWAY,
};

/// For whoever wants the pins meanwhile. It is what every tool calls it, in both languages.
const NAME: &str = "Wiegand";

/// It takes its pins when somebody listens, and gives them back when nobody does. When somebody else takes them meanwhile
/// it hears nothing, until they are free again. The 5 V that many readers live from are up to the job, because the person
/// may say no to them.
pub struct DoorPort<'b> {
    /// With the bench, which has the contact.
    brings: Brings<'b>,
    stage: Stage<'b>,
    /// What went wrong last, because a bad contact says the same thing ten times a second.
    wrong: Option<Said>,
}

#[expect(clippy::large_enum_variant, reason = "the job needs the room for it either way")]
enum Stage<'b> {
    /// Nobody listens.
    Rests,
    /// Somebody else has the pins. Asks again then.
    Away(Instant),
    Comes(Wish),
    Hears {
        door: Door<'b>,
        loan: Loan,
    },
}

impl<'b> DoorPort<'b> {
    pub const fn new(brings: Brings<'b>) -> Self {
        Self { brings, stage: Stage::Rests, wrong: None }
    }

    /// The driver, while this has the pins. Else the waker hears when to look again.
    fn door(&mut self, waker: Option<&Waker>) -> Result<Option<&mut Door<'b>>, Refusal> {
        loop {
            match &mut self.stage {
                Stage::Rests => return Ok(None),
                Stage::Away(until) if Instant::now() < *until => {
                    if let Some(waker) = waker {
                        embassy_time_driver::schedule_wake(until.as_ticks(), waker);
                    }
                    return Ok(None);
                }
                Stage::Away(_) => self.stage = Ask::again(NAME, WIRES).map_or_else(|_| away(), Stage::Comes),
                Stage::Comes(wish) => {
                    let Poll::Ready(loan) = wish.look(waker) else { return Ok(None) };
                    self.stage = away();
                    if let Ok(loan) = loan {
                        self.stage = Stage::Hears { door: Door::new(&loan.with(self.brings))?, loan };
                    }
                }
                Stage::Hears { loan, .. } if loan.look(waker).is_ready() => self.stage = away(),
                Stage::Hears { .. } => break,
            }
        }
        Ok(if let Stage::Hears { door, .. } = &mut self.stage { Some(door) } else { None })
    }
}

fn away<'b>() -> Stage<'b> {
    Stage::Away(Instant::now() + AWAY)
}

impl DoorReader for DoorPort<'_> {
    fn begin(&mut self, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        if !self.brings.parts().has(Parts::pin(Pin::OneWire)) {
            return Err(Taken::default());
        }
        self.stage = Stage::Comes(Ask::new(NAME, WIRES).taking_over(takes_over).asleep().lend()?);
        // So that it hears from here on when the pins are free.
        if self.door(None).is_err() {
            // Another tool of the same job has one, and that is no name to say.
            self.rest();
            return Err(Taken::default());
        }
        Ok(())
    }

    /// Only what is right. The rest goes to the log, because a wrong number would open nothing and say nothing.
    fn poll_code(&mut self, cx: &mut Context<'_>) -> Poll<DoorCode> {
        loop {
            let door = match self.door(Some(cx.waker())) {
                Ok(Some(door)) => door,
                Ok(None) => return Poll::Pending,
                // Another tool of the same job has one now.
                Err(_) => continue,
            };
            let said = ready!(door.poll_hear(cx));
            match said {
                Said::Card(bits) => {
                    self.wrong = None;
                    return Poll::Ready(DoorCode { value: bits.value, bits: bits.count, is_key: false });
                }
                Said::Key(rom) => {
                    self.wrong = None;
                    return Poll::Ready(DoorCode { value: u64::from_be_bytes(rom.0), bits: 64, is_key: true });
                }
                Said::NoCard(_) | Said::NoKey(_) | Said::Keys => {
                    if self.wrong.replace(said) != Some(said) {
                        defmt::warn!("no code of a door: {}", defmt::Debug2Format(&said));
                    }
                }
            }
        }
    }

    fn rest(&mut self) {
        (self.stage, self.wrong) = (Stage::Rests, None);
    }
}
