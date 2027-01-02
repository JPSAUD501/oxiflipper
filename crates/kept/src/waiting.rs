// SPDX-License-Identifier: GPL-3.0-only

use crate::{Key, Unkept};

/// What is to be kept and is not written yet: the newest value of each number, in `ROOM` bytes. The one that waits for the
/// longest time comes first. Before each are four bytes: its number, with a bit for one that the flash did not take, which
/// change it is, and its length. A value has its version as its first byte, and one that is to be taken away has none.
pub struct Waiting<const ROOM: usize> {
    last: u8,
    used: u16,
    bytes: [u8; ROOM],
}

const HEAD: usize = 4;
const REFUSED: u8 = 0x80;

/// One value that waits. It is of no use once another one took its place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ticket {
    pub number: u8,
    pub is_refused: bool,
    change: u8,
    /// With its version, and 0 when it is to be taken away.
    pub length: u16,
}

impl Ticket {
    fn end(self, at: usize) -> usize {
        at + HEAD + usize::from(self.length)
    }
}

impl<const ROOM: usize> Default for Waiting<ROOM> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const ROOM: usize> Waiting<ROOM> {
    pub const fn new() -> Self {
        Self { last: 0, used: 0, bytes: [0; ROOM] }
    }

    /// The one that starts here, and where the next one does.
    fn next(&self, at: &mut usize) -> Option<(usize, Ticket)> {
        let (from, all) = (*at, self.bytes.get(..usize::from(self.used))?);
        let [number, change, low, high] = *all.get(from..)?.first_chunk()?;
        let is_refused = number & REFUSED != 0;
        let length = u16::from_le_bytes([low, high]);
        let ticket = Ticket { number: number & !REFUSED, is_refused, change, length };
        *at = ticket.end(from);
        Some((from, ticket))
    }

    /// All that wait, the one that waits for the longest time first.
    pub fn each(&self) -> impl Iterator<Item = Ticket> {
        let mut at = 0;
        core::iter::from_fn(move || self.next(&mut at)).map(|(_, ticket)| ticket)
    }

    fn find(&self, number: u8) -> Option<(usize, Ticket)> {
        let mut at = 0;
        loop {
            let found = self.next(&mut at)?;
            if found.1.number == number {
                return Some(found);
            }
        }
    }

    /// What counts for this number and is not written yet: its version and its bytes, or nothing when it is to be taken away.
    pub fn show(&self, number: u8) -> Option<&[u8]> {
        let (at, ticket) = self.find(number)?;
        self.bytes.get(at + HEAD..ticket.end(at))
    }

    /// Gives its bytes from this one on, as [`Store::keep`](crate::Store::keep) asks for them.
    pub fn read(&self, ticket: Ticket, from: usize, into: &mut [u8]) -> bool {
        let there = self.find(ticket.number).filter(|(_, there)| there.change == ticket.change);
        let bytes = there.and_then(|(at, _)| self.bytes.get(at + HEAD + from..)?.get(..into.len()));
        bytes.map(|bytes| into.copy_from_slice(bytes)).is_some()
    }

    /// From now on this value counts. `fill` writes what comes next at the start of what it gets, and says how much,
    /// until it is none.
    ///
    /// When there is no room for it beside all that waits, that one goes on to count. The one of before gives its room up
    /// as soon as there is enough then for the longest value of this number, so whoever has room beside all others always
    /// has it. Only one that is [too long](Unkept::TooLong) can so lose what waited.
    pub fn keep(&mut self, key: Key, version: u8, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept> {
        let (longest, mut length) = (key.longest(), 1);
        loop {
            let from = usize::from(self.used) + HEAD;
            let most = longest.min(ROOM.saturating_sub(from));
            while length < most {
                match fill(&mut self.bytes[from + length..from + most]) {
                    0 => return self.put(key.number, version, length),
                    count => length = most.min(length + count),
                }
            }
            let mut next = [0];
            if most > 0 && fill(&mut next) == 0 {
                return self.put(key.number, version, length);
            }
            if length == longest {
                return Err(Unkept::TooLong);
            }
            let (at, before) = self.find(key.number).ok_or(Unkept::NoRoom)?;
            if ROOM + before.end(at) < from + at + longest {
                return Err(Unkept::NoRoom);
            }
            let from = from + at - before.end(at);
            self.remove(at, before);
            // With no room at all, nothing was asked for yet.
            if most > 0 {
                self.bytes[from + length] = next[0];
                length += 1;
            }
        }
    }

    /// From now on there is no value of this number.
    pub fn forget(&mut self, number: u8) -> Result<(), Unkept> {
        self.put(number, 0, 0)
    }

    /// The bytes are there already, behind all others and with room for what comes before them.
    fn put(&mut self, number: u8, version: u8, length: usize) -> Result<(), Unkept> {
        if let Some((at, before)) = self.find(number) {
            self.remove(at, before);
        }
        if usize::from(self.used) + HEAD + length > ROOM {
            return Err(Unkept::NoRoom);
        }
        self.last = self.last.wrapping_add(1);
        let from = usize::from(self.used);
        let [low, high] = (length as u16).to_le_bytes();
        self.bytes[from..from + HEAD].copy_from_slice(&[number, self.last, low, high]);
        if length > 0 {
            self.bytes[from + HEAD] = version;
        }
        self.used += (HEAD + length) as u16;
        Ok(())
    }

    /// Nothing waits anymore, and what is in the flash counts again.
    pub fn clear(&mut self) {
        self.used = 0;
    }

    /// What lies behind it comes forward, also what is not one of them yet.
    fn remove(&mut self, at: usize, ticket: Ticket) {
        self.bytes.copy_within(ticket.end(at).., at);
        self.used -= (ticket.end(at) - at) as u16;
    }

    /// It is in the flash now, so it does not have to wait here. Or it could not be written: then it goes on to count for as
    /// long as the device is on, and is not tried again by itself.
    pub fn written(&mut self, ticket: Ticket, is_written: bool) {
        match self.find(ticket.number).filter(|(_, there)| there.change == ticket.change) {
            Some((at, there)) if is_written => self.remove(at, there),
            Some((at, _)) => self.bytes[at] |= REFUSED,
            None => {}
        }
    }

    /// Those that could not be written get one more chance.
    pub fn try_again(&mut self) {
        let mut at = 0;
        while let Some((from, _)) = self.next(&mut at) {
            self.bytes[from] &= !REFUSED;
        }
    }
}
