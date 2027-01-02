// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::{Future, poll_fn},
    task::Poll,
};

use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex},
    waitqueue::AtomicWaker,
};
use oxiflipper_kit::{Ending, News, Part, Refusal, nfc::Frame};

/// Of the field that every reader has.
const HERTZ: u32 = 13_560_000;
/// How many frames wait for the app. A reader says one and waits for its answer, and may ask once more.
pub(crate) const FRAMES: usize = 2;
/// A reader that comes, chooses the card, says so much and leaves, and one that comes after it.
const SIGNS: usize = FRAMES + 6;

/// How a use of the radio ended. It is told after all that came before it, and there is always room for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum End {
    Ended(Ending),
    Lost(Refusal),
}

impl End {
    pub fn result(self) -> Result<Ending, Refusal> {
        match self {
            Self::Ended(ending) => Ok(ending),
            Self::Lost(refusal) => Err(refusal),
        }
    }
}

/// What the app hears, without the frame itself.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sign {
    Field(bool),
    Chosen,
    Frame,
}

/// What the app hears next.
#[derive(Clone, Copy)]
pub struct Said(What);

#[derive(Clone, Copy)]
enum What {
    Sign(Sign),
    End(End),
}

impl Said {
    /// None is a frame that is not there.
    pub fn news(self, frame: Option<&Frame>) -> Option<News<'_>> {
        Some(match self.0 {
            What::Sign(Sign::Field(is_there)) => News::Field(Part::Nfc, is_there.then_some(HERTZ)),
            What::Sign(Sign::Chosen) => News::Chosen,
            What::Sign(Sign::Frame) => News::Frame(frame?),
            What::End(End::Ended(ending)) => News::Ended(Part::Nfc, ending),
            What::End(End::Lost(refusal)) => News::Lost(Part::Nfc, refusal),
        })
    }

    pub(crate) fn is_frame(self) -> bool {
        matches!(self.0, What::Sign(Sign::Frame))
    }

    pub(crate) fn end(self) -> Option<End> {
        if let What::End(end) = self.0 { Some(end) } else { None }
    }
}

/// What the interrupt of a card and the tasks both have, beside the card itself.
pub(crate) struct Signs {
    inner: Mutex<CriticalSectionRawMutex, RefCell<Inner>>,
    told: AtomicWaker,
}

struct Inner {
    signs: [Option<Sign>; SIGNS],
    ending: Option<End>,
    is_card: bool,
}

impl Signs {
    pub const fn new() -> Self {
        let inner = Inner { signs: [None; _], ending: None, is_card: false };
        Self { inner: Mutex::new(RefCell::new(inner)), told: AtomicWaker::new() }
    }

    fn with<T>(&self, then: impl FnOnce(&mut Inner) -> T) -> T {
        self.inner.lock(|inner| then(&mut inner.borrow_mut()))
    }

    /// What nobody has room for is lost. It says how many frames waited before this, when it is not.
    pub fn tell(&self, sign: Sign) -> Option<usize> {
        let waiting = self.with(|inner| {
            let waiting = inner.signs.iter().filter(|sign| **sign == Some(Sign::Frame)).count();
            if sign == Sign::Frame && waiting == FRAMES {
                return None;
            }
            *inner.signs.iter_mut().find(|sign| sign.is_none())? = Some(sign);
            Some(waiting)
        });
        self.told.wake();
        waiting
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
    pub fn start(&self, is_card: bool) {
        self.with(|inner| *inner = Inner { signs: [None; _], ending: None, is_card });
    }

    /// Whether the device is a card. It is none as soon as a person ends that, also while the radio still is.
    pub fn is_card(&self) -> bool {
        self.with(|inner| inner.is_card)
    }

    /// The next of them, and at last how it ended. `only_ends` is for an app that hears nothing else now.
    pub fn take(&self, only_ends: bool) -> Option<Said> {
        self.with(|inner| {
            if only_ends || inner.signs[0].is_none() {
                return inner.ending.take().map(What::End);
            }
            inner.signs.rotate_left(1);
            inner.signs[SIGNS - 1].take().map(What::Sign)
        })
        .map(Said)
    }

    /// Waits for the next that this takes. It takes nothing when it is dropped before that.
    pub fn next(&self, mut take: impl FnMut() -> Option<Said>) -> impl Future<Output = Said> {
        poll_fn(move |cx| {
            self.told.register(cx.waker());
            take().map_or(Poll::Pending, Poll::Ready)
        })
    }
}
