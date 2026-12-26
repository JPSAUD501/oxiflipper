// SPDX-License-Identifier: GPL-3.0-only

//! Whom the person stopped with Back. It is no lock: what protects the person is that a program hears that this was their
//! decision, so each one is told, however late it comes.

use core::array;

use oxiflipper_protocol::oxi::{ActorWay, Problem, ProblemCode};

use crate::{
    SEEN_FOR, SessionId, WAYS,
    pairings::{MOST_PAIRINGS, Paired},
    problem,
};

/// How long a program that Back stopped can do no more than read, in milliseconds.
///
/// What tries again by itself, with pauses of 1, 2 and 4 seconds, has given up by then, and the person had the time to see
/// who it was. Whoever tells an agent to go on needs about as long to type it, so they do not notice.
pub const REFUSED_FOR: u64 = 10_000;

const PLACES: usize = MOST_PAIRINGS + WAYS;

/// A program as the person can stop it: a pairing, whichever way it comes by, or all that nobody paired and that come the
/// same way, as nothing tells those apart.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place(usize);

impl Place {
    pub const fn of(way: ActorWay, paired: Option<Paired>) -> Self {
        match paired {
            Some(Paired(place)) => Self(place),
            None => Self(MOST_PAIRINGS + way as usize),
        }
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (0..PLACES).map(Self)
    }
}

#[derive(Clone, Copy)]
struct Stop {
    at: u64,
    /// The only session that it is about, as far as that is known.
    only: Option<SessionId>,
    /// The number of its event.
    event: u32,
    /// It was refused since, so it knows.
    is_heard: bool,
    tried_at: Option<u64>,
}

impl Stop {
    fn left(&self, now: u64) -> u64 {
        (self.at + REFUSED_FOR).saturating_sub(now)
    }
}

pub(crate) struct Stops([Option<Stop>; PLACES]);

impl Stops {
    /// Not a constant, or its empty places would be in flash.
    pub fn new() -> Self {
        Self(array::from_fn(|_| None))
    }

    /// The person pressed Back on what a session does.
    pub fn stop(&mut self, place: Place, session: SessionId, event: u32, now: u64) {
        self.add(place, Stop { at: now, only: Some(session), event, is_heard: false, tried_at: None }, now);
    }

    /// Back once more on one that was stopped before.
    pub fn stop_again(&mut self, place: Place, event: u32, now: u64) {
        if let Some(stop) = &mut self.0[place.0] {
            *stop = Stop { at: now, only: stop.only, event, is_heard: false, tried_at: None };
        }
    }

    /// Of two that share a place the later one counts, and both programs hear of it.
    fn add(&mut self, place: Place, mut stop: Stop, now: u64) {
        if let Some(own) = self.get(place, now) {
            stop.only = stop.only.filter(|only| own.only == Some(*only));
            stop.is_heard &= own.is_heard;
            if own.at > stop.at {
                (stop.at, stop.event) = (own.at, own.event);
            }
        }
        self.0[place.0] = Some(stop);
    }

    /// One that is not over: its time runs, or its program does not know of it.
    fn get(&self, place: Place, now: u64) -> Option<&Stop> {
        self.0[place.0].as_ref().filter(|stop| !stop.is_heard || stop.left(now) > 0)
    }

    pub fn is_stopped(&self, place: Place, now: u64) -> bool {
        self.get(place, now).is_some()
    }

    /// Whether a program may do no more than read. One that `understands` why is refused once also when the time is over.
    /// For one that does not, that would only be something that fails.
    pub fn refuses(&self, place: Place, understands: bool, now: u64) -> bool {
        self.get(place, now).is_some_and(|stop| understands || stop.left(now) > 0)
    }

    /// A program tried, and was refused.
    pub fn refused(&mut self, place: Place, understands: bool, now: u64) {
        if let Some(stop) = &mut self.0[place.0] {
            stop.is_heard |= understands;
            stop.tried_at = Some(now);
        }
    }

    pub fn tried_lately(&self, place: Place, now: u64) -> bool {
        self.0[place.0].and_then(|stop| stop.tried_at).is_some_and(|at| now < at + SEEN_FOR)
    }

    /// A session has another place from now on. True when it was stopped, and then it still is.
    pub fn carry(&mut self, session: SessionId, from: Place, to: Place, now: u64) -> bool {
        let Some(stop) = self.get(from, now).copied() else { return false };
        self.add(to, Stop { only: Some(session), ..stop }, now);
        true
    }

    /// The session is not there any more. When the stop was only about that, all others are free.
    pub fn leave(&mut self, session: SessionId, place: Place) {
        self.0[place.0].take_if(|stop| stop.only == Some(session));
    }

    pub fn clear(&mut self, place: Place) {
        self.0[place.0] = None;
    }

    /// The number of the event that says it, and when that was.
    pub fn event(&self, place: Place, now: u64) -> Option<(u32, u64)> {
        self.get(place, now).map(|stop| (stop.event, stop.at))
    }

    /// For how much longer a program is refused.
    pub fn left(&self, place: Place, now: u64) -> u32 {
        self.0[place.0].map_or(0, |stop| u32::try_from(stop.left(now)).unwrap_or(u32::MAX))
    }

    /// What a program hears about a code.
    pub fn explain(&self, code: ProblemCode, place: Place, now: u64) -> Problem<'static> {
        let again_after_ms = if code == ProblemCode::StoppedByPerson { self.left(place, now) } else { 0 };
        Problem { again_after_ms, ..problem(code) }
    }
}
