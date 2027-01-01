// SPDX-License-Identifier: GPL-3.0-only

//! A reader of doors on the header.

#![allow(dead_code, reason = "no job listens to a door yet")]

use core::task::{Context, Poll, Waker, ready};

use embassy_time::{Duration, Instant};
use oxiflipper_header::{self as wires, Parts, Pin};
use oxiflipper_ports::{DoorCode, DoorNews, DoorReader, Taken, Unread};

use crate::header::{
    Refusal,
    door::{Door, Said, WIRES},
    edges::News,
    owner::{self, Ask, Brings, Loan, Wish},
    serial::AWAY,
};

/// For whoever wants the pins meanwhile. It is what every tool calls it, in both languages.
const NAME: &str = "Wiegand";

/// The same thing wrong within this time is the same bad contact, which says it ten times a second.
const SAME: Duration = Duration::from_secs(1);
/// Fewer bits than this are of a wire that somebody touched, and not of a card.
const FEWEST: u8 = 4;

/// It takes its pins when somebody listens, and gives them back when nobody does. When somebody else takes them meanwhile
/// it says so and hears nothing, until they are free again. The 5 V that many readers live from are up to the job, because
/// the person may say no to them.
pub struct DoorPort<'b> {
    /// The bench, which has the contact.
    brings: Option<Brings<'b>>,
    news: &'b News,
    stage: Stage<'b>,
    /// Somebody took the pins away, and the job does not know it yet.
    is_lost: bool,
    /// What was wrong last, and when.
    wrong: Option<(Said, Instant)>,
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
    /// Without the bench nobody can listen, so a job of another tool needs none for this.
    ///
    /// # Safety
    /// It is dropped and never forgotten, or the interrupts go on with what is no longer there.
    pub const unsafe fn new(brings: Option<Brings<'b>>, news: &'b News) -> Self {
        Self { brings, news, stage: Stage::Rests, is_lost: false, wrong: None }
    }

    /// Gets the pins as soon as they are free. Until then the waker hears when to look again.
    fn go_on(&mut self, waker: Option<&Waker>) -> Result<(), Refusal> {
        loop {
            match &mut self.stage {
                Stage::Rests => return Ok(()),
                Stage::Away(until) if Instant::now() < *until => {
                    if let Some(waker) = waker {
                        embassy_time_driver::schedule_wake(until.as_ticks(), waker);
                    }
                    return Ok(());
                }
                Stage::Away(_) => self.stage = Ask::again(NAME, WIRES).map_or_else(|_| away(), Stage::Comes),
                Stage::Comes(wish) => {
                    let Poll::Ready(loan) = wish.look(waker) else { return Ok(()) };
                    self.stage = away();
                    if let (Ok(loan), Some(brings)) = (loan, self.brings) {
                        // SAFETY: whoever made this drops it, with the door.
                        let door = unsafe { Door::new(&loan.with(brings), self.news) }?;
                        self.stage = Stage::Hears { door, loan };
                    }
                }
                Stage::Hears { loan, .. } if loan.look(waker).is_ready() => (self.stage, self.is_lost) = (away(), true),
                Stage::Hears { .. } => return Ok(()),
            }
        }
    }

    /// Whether it is worth to tell the job of it.
    fn is_new(&mut self, said: Said) -> bool {
        let now = Instant::now();
        let before = self.wrong.replace((said, now));
        !before.is_some_and(|(before, at)| before == said && now < at + SAME)
    }
}

/// How the job hears of what is no code. A wire that was touched is nothing.
const fn unread(said: Said) -> Option<Unread> {
    match said {
        Said::Card(_) | Said::Key(_) => None,
        Said::NoCard(wires::Unread::Length(count)) if count < FEWEST => None,
        Said::NoCard(wires::Unread::Length(count)) => Some(Unread::Length(count)),
        Said::NoCard(wires::Unread::Lost | wires::Unread::TooMany) => Some(Unread::Bits),
        Said::NoCard(wires::Unread::Mixed) | Said::Keys => Some(Unread::Several),
        Said::NoKey(_) => Some(Unread::Check),
    }
}

fn away<'b>() -> Stage<'b> {
    Stage::Away(Instant::now() + AWAY)
}

impl DoorReader for DoorPort<'_> {
    fn begin(&mut self, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        if !self.brings.is_some_and(|brings| brings.parts().has(Parts::pin(Pin::OneWire))) {
            return Err(Taken::default());
        }
        self.stage = Stage::Comes(Ask::new(NAME, WIRES).taking_over(takes_over).asleep().lend()?);
        // So that it hears from here on when the pins are free.
        if self.go_on(None).is_err() {
            // Another tool of the same job has one, and that is no name to say.
            self.rest();
            return Err(Taken::default());
        }
        Ok(())
    }

    fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<DoorNews> {
        loop {
            if self.go_on(Some(cx.waker())).is_err() {
                // Another tool of the same job has one now.
                continue;
            }
            if core::mem::take(&mut self.is_lost) {
                let by = owner::user(WIRES).unwrap_or_default();
                return Poll::Ready(DoorNews::Taken(Taken { by, is_cable: false }));
            }
            let Stage::Hears { door, .. } = &mut self.stage else { return Poll::Pending };
            let said = ready!(door.poll_hear(cx));
            match said {
                Said::Card(bits) => {
                    let code = DoorCode { value: bits.value, bits: bits.count, is_key: false };
                    return Poll::Ready(DoorNews::Code(code));
                }
                Said::Key(rom) => {
                    let code = DoorCode { value: u64::from_be_bytes(rom.0), bits: 64, is_key: true };
                    return Poll::Ready(DoorNews::Code(code));
                }
                Said::NoCard(_) | Said::NoKey(_) | Said::Keys => {
                    let Some(unread) = unread(said).filter(|_| self.is_new(said)) else { continue };
                    defmt::warn!("no code of a door: {}", defmt::Debug2Format(&said));
                    return Poll::Ready(DoorNews::Unread(unread));
                }
            }
        }
    }

    fn rest(&mut self) {
        (self.stage, self.is_lost, self.wrong) = (Stage::Rests, false, None);
    }
}
