// SPDX-License-Identifier: GPL-3.0-only

use core::cell::RefCell;
use core::future::poll_fn;
use core::task::Poll;

use embassy_sync::{
    blocking_mutex::{Mutex, raw::RawMutex},
    waitqueue::MultiWakerRegistration,
};

use crate::{State, Step};

/// How many can listen at once without asking again and again: the interface, two sessions with a program, and what is read
/// again from a new card.
const LISTENERS: usize = 8;

/// How the card is, and who wants to hear when that changes.
pub(crate) struct News {
    /// There is none until somebody looked at the slot.
    pub state: Option<State>,
    wakers: MultiWakerRegistration<LISTENERS>,
}

impl News {
    pub const fn new() -> Self {
        Self { state: None, wakers: MultiWakerRegistration::new() }
    }

    pub fn say(&mut self, state: State) {
        if self.state.replace(state) != Some(state) {
            self.wakers.wake();
        }
    }
}

/// How the card is for whoever uses its files, shows it or tells a program about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// There is none, or the person may take it out.
    Missing,
    /// It is there, and nobody can use it yet.
    Reading,
    Ready {
        /// It tells a card that came back from another one.
        serial: u32,
    },
    Bad(Step),
}

impl From<State> for Seen {
    fn from(state: State) -> Self {
        match state {
            State::Empty | State::Released => Self::Missing,
            State::Starting | State::Formatting => Self::Reading,
            State::Ready { identity, .. } => Self::Ready { serial: identity.serial() },
            State::Unread { step, .. } => Self::Bad(step),
        }
    }
}

/// Hears each change of the card once, and first how it is. Whoever does not listen for a while hears only what is true
/// by then.
pub struct Listener<'k, M: RawMutex> {
    news: &'k Mutex<M, RefCell<News>>,
    last: Option<Seen>,
}

impl<'k, M: RawMutex> Listener<'k, M> {
    pub(crate) const fn new(news: &'k Mutex<M, RefCell<News>>) -> Self {
        Self { news, last: None }
    }

    /// Nothing is lost when this is dropped.
    pub async fn next(&mut self) -> Seen {
        poll_fn(|cx| {
            self.news.lock(|news| {
                let news = &mut *news.borrow_mut();
                let seen = news.state.map(Seen::from);
                if let Some(seen) = seen
                    && self.last.replace(seen) != Some(seen)
                {
                    return Poll::Ready(seen);
                }
                news.wakers.register(cx.waker());
                Poll::Pending
            })
        })
        .await
    }
}
