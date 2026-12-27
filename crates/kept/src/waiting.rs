// SPDX-License-Identifier: GPL-3.0-only

use core::cell::RefCell;

use crate::{Bytes, Changed, Key, Unkept};

/// For how long no key was pressed when pages are erased, in milliseconds. A starting point.
pub const QUIET: u64 = 2000;

/// What is to be kept and is not written yet: the newest value of each name. It takes `ROOM` bytes, for at most `MOST`
/// names.
#[derive(Debug)]
pub struct Waiting<'k, const MOST: usize, const ROOM: usize> {
    /// The name that waits for the longest time comes first, also when its value changed since. Their bytes are in the same order, one right after the other.
    places: [Option<Place<'k>>; MOST],
    bytes: [u8; ROOM],
    last: u32,
}

#[derive(Clone, Copy, Debug)]
struct Place<'k> {
    ticket: Ticket<'k>,
    is_refused: bool,
}

/// One value that waits. It is of no use once another one took its place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ticket<'k> {
    key: Key<'k>,
    version: u8,
    length: Option<usize>,
    number: u32,
}

/// What counts for when something may be written.
#[derive(Clone, Copy, Default, Debug)]
pub struct Moment {
    /// In milliseconds, as the next one.
    pub now: u64,
    pub last_key: Option<u64>,
    /// Something goes on whose time counts, so nothing is written at all.
    pub is_timed: bool,
    /// Somebody waits until all of it is written, so nobody waits for the person to be done with the keys.
    pub is_awaited: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next<'k> {
    /// Not before something changes.
    Nothing,
    /// To look again then.
    At(u64),
    Write(Ticket<'k>),
}

impl<'k> Ticket<'k> {
    pub const fn key(&self) -> &Key<'k> {
        &self.key
    }

    /// How the bytes are meant.
    pub const fn version(&self) -> u8 {
        self.version
    }

    /// `None` when the value is to be taken away.
    pub const fn length(&self) -> Option<usize> {
        self.length
    }

    /// The bytes, for as long as no other one takes its place. For [`Store::keep`](crate::Store::keep).
    pub fn bytes<'w, const MOST: usize, const ROOM: usize>(
        self,
        waiting: &'w RefCell<Waiting<'k, MOST, ROOM>>,
    ) -> impl Bytes + use<'w, 'k, MOST, ROOM> {
        Waits { waiting, ticket: self }
    }
}

struct Waits<'w, 'k, const MOST: usize, const ROOM: usize> {
    waiting: &'w RefCell<Waiting<'k, MOST, ROOM>>,
    ticket: Ticket<'k>,
}

impl<const MOST: usize, const ROOM: usize> Bytes for Waits<'_, '_, MOST, ROOM> {
    fn length(&self) -> usize {
        self.ticket.length.unwrap_or(0)
    }

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Changed> {
        self.waiting.borrow().bytes_of(&self.ticket).ok_or(Changed)?.read(from, into)
    }
}

impl<const MOST: usize, const ROOM: usize> Default for Waiting<'_, MOST, ROOM> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'k, const MOST: usize, const ROOM: usize> Waiting<'k, MOST, ROOM> {
    pub const fn new() -> Self {
        Self { places: [None; MOST], bytes: [0; ROOM], last: 0 }
    }

    /// From now on this value counts. `fill` writes what comes next at the start of what it gets, and says how much,
    /// until it is none.
    ///
    /// When there is no room for it beside all that waits, that one goes on to count. The one of before gives its room up
    /// as soon as there is enough then for the longest value of this name, so whoever has room beside all others always
    /// has it. Only one that is [too long](Unkept::TooLong) can so lose what waited.
    pub fn keep(&mut self, key: Key<'k>, version: u8, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept> {
        let mut length = 0;
        loop {
            let start = used(&self.places);
            let most = key.limit().min(ROOM - start);
            while length < most {
                match fill(&mut self.bytes[start + length..start + most]) {
                    0 => return self.put(key, version, Some(length)),
                    count => length = most.min(length + count),
                }
            }
            let mut next = [0];
            if fill(&mut next) == 0 {
                return self.put(key, version, Some(length));
            }
            if length == key.limit() {
                return Err(Unkept::TooLong);
            }
            let before = self.named(&key).ok_or(Unkept::NoRoom)?;
            let left = ROOM - start + used(&self.places[before..=before]);
            if left < key.limit() {
                return Err(Unkept::NoRoom);
            }
            self.remove(before);
            self.bytes[used(&self.places) + length] = next[0];
            length += 1;
        }
    }

    /// From now on there is no value of this name.
    pub fn forget(&mut self, key: Key<'k>) -> Result<(), Unkept> {
        self.put(key, 0, None)
    }

    /// The bytes are there already, behind all others.
    fn put(&mut self, key: Key<'k>, version: u8, length: Option<usize>) -> Result<(), Unkept> {
        let before = self.named(&key);
        match before {
            Some(at) => self.remove(at),
            None if self.places.iter().all(Option::is_some) => return Err(Unkept::NoRoom),
            None => {}
        }
        self.last = self.last.wrapping_add(1);
        let ticket = Ticket { key, version, length, number: self.last };
        let last = self.places.iter().flatten().count();
        self.places[last] = Some(Place { ticket, is_refused: false });
        if let Some(at) = before {
            let (start, end) = (used(&self.places[..at]), used(&self.places[..=last]));
            self.bytes[start..end].rotate_right(length.unwrap_or(0));
            self.places[at..=last].rotate_right(1);
        }
        Ok(())
    }

    /// Nothing waits anymore, and what is in the flash counts again.
    pub fn clear(&mut self) {
        self.places.fill(None);
    }

    fn remove(&mut self, at: usize) {
        let (start, end) = (used(&self.places[..at]), used(&self.places[..=at]));
        self.bytes.copy_within(end.., start);
        self.places[at] = None;
        self.places[at..].rotate_left(1);
    }

    /// What counts for this name and is not written yet, with its bytes.
    pub fn find(&self, key: &Key<'_>) -> Option<(Ticket<'k>, &[u8])> {
        let ticket = self.places[self.named(key)?]?.ticket;
        Some((ticket, self.bytes_of(&ticket)?))
    }

    fn named(&self, key: &Key<'_>) -> Option<usize> {
        self.places.iter().flatten().position(|place| place.ticket.key.name() == key.name())
    }

    fn place(&self, ticket: &Ticket<'_>) -> Option<usize> {
        self.places.iter().flatten().position(|place| place.ticket.number == ticket.number)
    }

    fn bytes_of(&self, ticket: &Ticket<'_>) -> Option<&[u8]> {
        let at = self.place(ticket)?;
        self.bytes.get(used(&self.places[..at])..used(&self.places[..=at]))
    }

    /// What to do now. `needs_erase` is [`Store::needs_erase`](crate::Store::needs_erase).
    pub fn next(&self, moment: Moment, needs_erase: impl Fn(&Key<'_>) -> bool) -> Next<'k> {
        if moment.is_timed || self.is_over() {
            return Next::Nothing;
        }
        let quiet = moment.last_key.map_or(0, |key| key + QUIET);
        let may_erase = moment.is_awaited || moment.now >= quiet;
        let mut left = self.places.iter().flatten().filter(|place| !place.is_refused).map(|place| place.ticket);
        // One that is shorter than it could be does not need all of its room.
        let as_it_is = |ticket: &Ticket<'k>| ticket.key.up_to(ticket.length.unwrap_or(0));
        left.find(|ticket| may_erase || !needs_erase(&as_it_is(ticket))).map_or(Next::At(quiet), Next::Write)
    }

    /// It is in the flash now, so it does not have to wait here.
    pub fn written(&mut self, ticket: &Ticket<'_>) {
        if let Some(at) = self.place(ticket) {
            self.remove(at);
        }
    }

    /// It could not be written. It goes on to count for as long as the device is on, and is not tried again by itself.
    pub fn refused(&mut self, ticket: &Ticket<'_>) {
        let number = ticket.number;
        let place = self.places.iter_mut().flatten().find(|place| place.ticket.number == number);
        if let Some(place) = place {
            place.is_refused = true;
        }
    }

    /// Those that could not be written get one more chance.
    pub fn try_again(&mut self) {
        self.places.iter_mut().flatten().for_each(|place| place.is_refused = false);
    }

    /// What waits counts, and the flash did not take it.
    pub fn is_failing(&self) -> bool {
        self.places.iter().flatten().any(|place| place.is_refused)
    }

    /// The name and the length of each value that waits, and no length for one that is to be taken away.
    pub fn each(&self) -> impl Iterator<Item = (&'k str, Option<usize>)> {
        self.places.iter().flatten().map(|place| (place.ticket.key.name(), place.ticket.length))
    }

    /// Everything is written.
    pub fn is_empty(&self) -> bool {
        self.places.iter().all(Option::is_none)
    }

    /// The value of this name is written, or was refused.
    pub fn is_settled(&self, key: &Key<'_>) -> bool {
        self.named(key).and_then(|at| self.places[at]).is_none_or(|place| place.is_refused)
    }

    /// Nothing is left that could still be written.
    pub fn is_over(&self) -> bool {
        self.places.iter().flatten().all(|place| place.is_refused)
    }
}

fn used(places: &[Option<Place<'_>>]) -> usize {
    places.iter().flatten().filter_map(|place| place.ticket.length).sum()
}
