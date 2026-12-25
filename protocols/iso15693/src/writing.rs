// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Ask, Bytes, Dialog, Frame, Question, Receive, Told, Trouble};

use crate::command::{LOCK, LOCK_AFI, LOCK_DSFID, LONG, READ, WRITE, WRITE_AFI, WRITE_DSFID, ask_block, ask_with};
use crate::{ANSWER, Card, Named, Refusal, WRITTEN, answered};

const TRIES: u8 = 3;

/// One thing that a tag has to do and to confirm.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Order {
    pub command: u8,
    /// Only for a command of a maker.
    pub maker: Option<u8>,
    pub parameters: Bytes<8>,
}

impl Order {
    pub fn new(command: u8, maker: Option<u8>, parameters: &[u8]) -> Self {
        let mut bytes = Bytes::new();
        bytes.extend(parameters);
        Self { command, maker, parameters: bytes }
    }

    pub fn write_afi(afi: u8) -> Self {
        Self::new(WRITE_AFI, None, &[afi])
    }

    pub fn write_dsfid(dsfid: u8) -> Self {
        Self::new(WRITE_DSFID, None, &[dsfid])
    }

    /// Nobody can take this back, and the same goes for the next two.
    pub fn lock_block(at: u16) -> Self {
        match u8::try_from(at) {
            Ok(at) => Self::new(LOCK, None, &[at]),
            Err(_) => Self::new(LOCK | LONG, None, &at.to_le_bytes()),
        }
    }

    pub fn lock_afi() -> Self {
        Self::new(LOCK_AFI, None, &[])
    }

    pub fn lock_dsfid() -> Self {
        Self::new(LOCK_DSFID, None, &[])
    }
}

/// Has a tag do something that it confirms.
///
/// Most tags answer when they are done. Some, such as those of Texas Instruments, wait until the reader sends the end of
/// a frame alone, and want the option flag in the question for that.
#[derive(Clone, Copy, Default, Debug)]
struct Telling {
    waits: bool,
    is_asked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Came {
    Done,
    Refused(Refusal),
    Nothing,
    /// The other half of the question is still to be sent.
    Later,
}

impl Telling {
    fn ask(&mut self, question: &mut Frame, write: impl FnOnce(&mut Frame, bool)) -> Ask {
        if self.is_asked {
            return Ask::Send(Question { pause: WRITTEN, ..Question::raw(ANSWER, Receive::Checked) });
        }
        write(question, self.waits);
        Ask::Send(Question::new(if self.waits { ANSWER } else { WRITTEN }))
    }

    fn told(&mut self, told: Told<'_>) -> Came {
        let answer = match told {
            Told::Checked(answer) => answered(answer),
            _ => None,
        };
        let is_first = self.waits && !self.is_asked;
        self.is_asked = is_first && answer.is_none();
        match answer {
            Some(Ok(_)) => Came::Done,
            Some(Err(refusal)) => Came::Refused(refusal),
            None if is_first => Came::Later,
            None => Came::Nothing,
        }
    }

    fn change(&mut self) {
        *self = Self { waits: !self.waits, is_asked: false };
    }
}

/// Has a tag carry out some orders, one after the other. The first one that it refuses ends that.
#[derive(Debug)]
pub struct Orders<'a> {
    orders: &'a [Order],
    done: usize,
    uid: [u8; 8],
    telling: Telling,
    tries: u8,
    has_changed: bool,
    refusal: Option<Refusal>,
}

impl<'a> Orders<'a> {
    pub fn new(orders: &'a [Order]) -> Self {
        let telling = Telling::default();
        Self { orders, done: 0, uid: [0; 8], telling, tries: 0, has_changed: false, refusal: None }
    }

    /// How many it carried out.
    pub fn done(&self) -> usize {
        self.done
    }

    /// Why it did not carry out the next one.
    pub fn refusal(&self) -> Option<Refusal> {
        self.refusal
    }

    fn change(&mut self) {
        self.telling.change();
        self.tries = 0;
        self.has_changed = true;
    }
}

impl<I: Named> Dialog<I> for Orders<'_> {
    fn chosen(&mut self, card: &I) {
        self.uid = card.uid();
        self.telling.is_asked = false;
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        let Some(order) = self.orders.get(self.done).filter(|_| self.refusal.is_none()) else { return Ask::Over };
        if self.tries == TRIES {
            if self.has_changed {
                return Ask::Fail(Trouble::Silent);
            }
            self.change();
        }
        let uid = self.uid;
        self.telling.ask(question, |question, waits| {
            ask_with(question, uid, order.command, order.maker, waits);
            question.extend(&order.parameters);
        })
    }

    fn told(&mut self, told: Told<'_>) {
        match self.telling.told(told) {
            // A lock that is there is what was asked for. The answer to the first time can have been lost.
            Came::Done | Came::Refused(Refusal::AlreadyLocked) => {
                self.done += 1;
                (self.tries, self.has_changed) = (0, false);
            }
            Came::Refused(Refusal::NotSupported | Refusal::NoSuchOption | Refusal::Unknown) if !self.has_changed => {
                self.change();
            }
            Came::Refused(refusal) => self.refusal = Some(refusal),
            Came::Nothing => self.tries += 1,
            Came::Later => {}
        }
    }
}

/// Puts the blocks of a card on a tag, and nothing else: its number stays what it is.
///
/// Each block is read first and left alone when it is right, and read again after it was written. So a writing that was
/// cut short can be started again, and what counts as written is really there. A block of the card that was never read
/// is not written, and no lock is touched: [`Orders`] are for that.
#[derive(Debug)]
pub struct Writing<'a> {
    card: &'a Card,
    uid: [u8; 8],
    at: u16,
    is_checking: bool,
    telling: Telling,
    tries: u8,
    /// How often this block was written.
    writes: u8,
    refusal: Option<Refusal>,
    /// It was turned off and on again since it last said something.
    has_woken: bool,
    outcome: Outcome,
}

/// How many blocks came to what end.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Outcome {
    pub written: u16,
    /// They were right before.
    pub same: u16,
    pub failed: u16,
    /// The first one that failed, and why, when the tag said it.
    pub first: Option<(u16, Option<Refusal>)>,
}

impl<'a> Writing<'a> {
    pub fn new(card: &'a Card) -> Self {
        let mut writing = Self {
            card,
            uid: [0; 8],
            at: 0,
            is_checking: true,
            telling: Telling::default(),
            tries: 0,
            writes: 0,
            refusal: None,
            has_woken: false,
            outcome: Outcome::default(),
        };
        writing.go_to(0);
        writing
    }

    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    /// The block that it is at.
    pub fn at(&self) -> u16 {
        self.at
    }

    fn go_to(&mut self, start: u16) {
        let is_known = |at: &u16| self.card.block(*at).is_some_and(|block| block.is_read);
        self.at = (start..self.card.kept()).find(is_known).unwrap_or(self.card.kept());
        (self.is_checking, self.tries, self.writes, self.refusal) = (true, 0, 0, None);
    }

    fn fail(&mut self) {
        self.outcome.failed += 1;
        self.outcome.first = self.outcome.first.or(Some((self.at, self.refusal)));
        self.go_to(self.at + 1);
    }

    /// The tag has these bytes in the block.
    fn told_block(&mut self, now: &[u8]) {
        let is_right = self.card.block(self.at).is_some_and(|block| block.data == now);
        match self.writes {
            0 if is_right => self.outcome.same += 1,
            _ if is_right => self.outcome.written += 1,
            TRIES => return self.fail(),
            writes => {
                // It was told and did not do it, so it may be a tag of the other kind.
                if writes > 0 {
                    self.telling.change();
                }
                (self.is_checking, self.tries) = (false, 0);
                return;
            }
        }
        self.go_to(self.at + 1);
    }
}

impl<I: Named> Dialog<I> for Writing<'_> {
    fn chosen(&mut self, card: &I) {
        self.uid = card.uid();
        self.telling.is_asked = false;
        (self.is_checking, self.tries) = (true, 0);
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        let Some(block) = self.card.block(self.at) else { return Ask::Over };
        if self.tries == TRIES {
            if self.has_woken {
                return Ask::Fail(Trouble::Silent);
            }
            self.has_woken = true;
            return Ask::Wake { turns_off: true };
        }
        let (uid, at) = (self.uid, self.at);
        if self.is_checking {
            ask_block(question, uid, READ, at, false);
            return Ask::Send(Question::new(ANSWER));
        }
        self.telling.ask(question, |question, waits| {
            ask_block(question, uid, WRITE, at, waits);
            question.extend(block.data);
        })
    }

    fn told(&mut self, told: Told<'_>) {
        if self.is_checking {
            let answer = match told {
                Told::Checked(answer) => answered(answer),
                _ => None,
            };
            self.has_woken &= answer.is_none();
            match answer {
                Some(Ok(now)) => self.told_block(now),
                Some(Err(refusal)) => {
                    self.refusal = self.refusal.or(Some(refusal));
                    self.fail();
                }
                None => self.tries += 1,
            }
            return;
        }
        match self.telling.told(told) {
            Came::Later => return,
            Came::Refused(refusal) => {
                self.refusal = Some(refusal);
                if let Refusal::Locked | Refusal::AlreadyLocked | Refusal::NoSuchBlock = refusal {
                    return self.fail();
                }
            }
            Came::Done | Came::Nothing => {}
        }
        // Whatever it says, only the block itself tells.
        self.writes += 1;
        (self.is_checking, self.tries) = (true, 0);
    }
}
