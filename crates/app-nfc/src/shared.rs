// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, task::Waker};

use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex},
    waitqueue::AtomicWaker,
};
use oxiflipper_kit::{
    Ending, News, Part, Refusal,
    nfc::{Card, Cycles, Frame, Front, Prepared, Reply},
};

/// Of the field that every reader has.
const HERTZ: u32 = 13_560_000;
/// How many frames wait for the app. A reader says one and waits for its answer, and may ask once more.
const FRAMES: usize = 2;
/// A reader that comes, chooses the card, says so much and leaves, and one that comes after it.
const SIGNS: usize = FRAMES + 6;

/// How a use of the radio ended. It is told after all that came before it, and there is always room for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum End {
    Ended(Ending),
    Lost(Refusal),
}

/// What the app hears, without the frame itself.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sign {
    Field(bool),
    Chosen,
    Frame,
}

/// What the interrupt of a card and the tasks both have.
pub(crate) struct Shared {
    inner: Mutex<CriticalSectionRawMutex, RefCell<Inner>>,
    told: AtomicWaker,
}

struct Inner {
    signs: [Option<Sign>; SIGNS],
    /// Those of the signs, and the place of the first.
    frames: [Frame; FRAMES],
    first: usize,
    ending: Option<End>,
    card: Option<Prepared>,
}

impl Inner {
    /// What nobody has room for is lost.
    fn put(&mut self, sign: Sign, frame: Option<&Frame>) {
        let Some(at) = self.signs.iter().position(Option::is_none) else { return };
        if let Some(frame) = frame {
            let waiting = self.signs.iter().filter(|sign| **sign == Some(Sign::Frame)).count();
            if waiting == FRAMES {
                return;
            }
            self.frames[(self.first + waiting) % FRAMES].clone_from(frame);
        }
        self.signs[at] = Some(sign);
    }

    fn take(&mut self, into: &mut Frame) -> Option<Sign> {
        let sign = self.signs[0].take()?;
        self.signs.rotate_left(1);
        if sign == Sign::Frame {
            into.clone_from(&self.frames[self.first]);
            self.first = (self.first + 1) % FRAMES;
        }
        Some(sign)
    }
}

impl Shared {
    pub const fn new() -> Self {
        Self {
            inner: Mutex::new(RefCell::new(Inner {
                signs: [None; _],
                frames: [const { Frame::new() }; _],
                first: 0,
                ending: None,
                card: None,
            })),
            told: AtomicWaker::new(),
        }
    }

    fn with<T>(&self, then: impl FnOnce(&mut Inner) -> T) -> T {
        self.inner.lock(|inner| then(&mut inner.borrow_mut()))
    }

    pub fn tell(&self, sign: Sign, frame: Option<&Frame>) {
        self.with(|inner| inner.put(sign, frame));
        self.told.wake();
    }

    pub fn end(&self, end: End) {
        self.with(|inner| inner.ending = Some(end));
        self.told.wake();
    }

    pub fn wake(&self) {
        self.told.wake();
    }

    /// Another use of the radio begins, or none. What the one before did not tell is of no use any more, and neither is how
    /// it ended.
    #[inline(never)] // The card goes over the stack.
    pub fn start(&self, front: Option<Front>) {
        self.with(|inner| {
            inner.signs = [None; _];
            inner.ending = None;
            inner.card = front.map(Prepared::new);
        });
    }

    /// Whether [`next`](Self::next) has something. `only_ends` is for an app that hears nothing else now.
    pub fn has_next(&self, waker: &Waker, only_ends: bool) -> bool {
        self.told.register(waker);
        self.with(|inner| inner.ending.is_some() || !only_ends && inner.signs[0].is_some())
    }

    /// The next news, and at last how it ended.
    pub fn next<'f>(&self, frame: &'f mut Frame, only_ends: bool) -> Option<News<'f>> {
        let (sign, ending) = self.with(|inner| {
            let sign = if only_ends { None } else { inner.take(frame) };
            (sign, if sign.is_none() { inner.ending.take() } else { None })
        });
        Some(match (sign, ending) {
            (Some(Sign::Field(is_there)), _) => News::Field(Part::Nfc, is_there.then_some(HERTZ)),
            (Some(Sign::Chosen), _) => News::Chosen,
            (Some(Sign::Frame), _) => News::Frame(frame),
            (None, Some(End::Ended(ending))) => News::Ended(Part::Nfc, ending),
            (None, Some(End::Lost(refusal))) => News::Lost(Part::Nfc, refusal),
            (None, None) => return None,
        })
    }

    /// Does this to the card of prepared answers. None is that the device is no card.
    pub fn with_card<T>(&self, then: impl FnOnce(&mut Prepared) -> T) -> Option<T> {
        self.with(|inner| inner.card.as_mut().map(then))
    }
}

/// The card that the device is, for the interrupt. The app may prepare an answer at any moment, so the answers are with what
/// both share, and the one that goes out is a copy.
pub(crate) struct Acting<'a> {
    shared: &'a Shared,
    is_there: bool,
    is_chosen: bool,
    answer: Frame,
}

impl<'a> Acting<'a> {
    pub const fn new(shared: &'a Shared) -> Self {
        Self { shared, is_there: false, is_chosen: false, answer: Frame::new() }
    }

    fn come(&mut self, is_chosen: bool) {
        if !self.is_there {
            self.is_there = true;
            self.shared.tell(Sign::Field(true), None);
        }
        if is_chosen && !self.is_chosen {
            self.is_chosen = true;
            self.shared.tell(Sign::Chosen, None);
        }
    }
}

enum Replied {
    Send { after: Cycles, is_last: bool },
    Silence,
    Sleep,
}

impl Card for Acting<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let answer = &mut self.answer;
        let heard = self.shared.with_card(|card| {
            let was_chosen = card.is_chosen();
            let reply = match card.heard(frame) {
                Reply::Send { frame, after, is_last } => {
                    answer.clone_from(frame);
                    Replied::Send { after, is_last }
                }
                Reply::Silence => Replied::Silence,
                Reply::Sleep => Replied::Sleep,
            };
            (was_chosen, card.is_chosen(), card.was_for_memory(), reply)
        });
        let Some((was_chosen, is_chosen, is_known, reply)) = heard else { return Reply::Silence };
        self.come(was_chosen || is_chosen);
        if was_chosen && !is_known {
            self.shared.tell(Sign::Frame, Some(frame));
        }
        match reply {
            Replied::Send { after, is_last } => Reply::Send { frame: &self.answer, after, is_last },
            Replied::Silence => Reply::Silence,
            Replied::Sleep => Reply::Sleep,
        }
    }

    fn chosen(&mut self) {
        self.shared.with_card(Card::chosen);
        self.come(true);
    }

    fn field_lost(&mut self) {
        self.shared.with_card(Card::field_lost);
        self.is_chosen = false;
        if core::mem::take(&mut self.is_there) {
            self.shared.tell(Sign::Field(false), None);
        }
    }
}
