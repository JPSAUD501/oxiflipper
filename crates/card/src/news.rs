// SPDX-License-Identifier: GPL-3.0-only

use embassy_sync::{blocking_mutex::raw::RawMutex, watch::Receiver};

use crate::{LISTENERS, State, Step};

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
    states: Receiver<'k, M, State, LISTENERS>,
    last: Option<Seen>,
}

impl<'k, M: RawMutex> Listener<'k, M> {
    pub(crate) fn new(states: Receiver<'k, M, State, LISTENERS>) -> Self {
        Self { states, last: None }
    }

    /// Nothing is lost when this is dropped.
    pub async fn next(&mut self) -> Seen {
        loop {
            let seen = Seen::from(self.states.changed().await);
            if self.last.replace(seen) != Some(seen) {
                return seen;
            }
        }
    }
}
