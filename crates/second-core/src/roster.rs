// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Address;
use oxiflipper_ports::{Store, Unkept};
use oxiflipper_storage::Stamp;

use crate::{Book, Device, Devices, kept};

const VERSION: u8 = 1;
/// The book, the kind and the bytes of the address, and the time.
const ENTRY: usize = 1 + 1 + 6 + SEEN;
const SEEN: usize = 7;
/// As many as one answer of the second core can have.
const MOST: usize = 32;

/// The devices that paired, of all books. Only the second core can read a book, and only the one that is open. So this
/// is what the person sees of the others.
#[derive(Clone, Debug)]
pub struct Roster {
    /// As it is kept: the version, and an entry for each from the one that was let in first.
    bytes: [u8; Self::LONGEST],
    numbers: [u16; MOST],
    count: usize,
    /// The last number that was given.
    last: u16,
}

/// A device that paired.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Known {
    /// It is of no other one while the device is on, and never 0.
    pub number: u32,
    pub book: Book,
    pub device: Device,
    /// When it was here last.
    pub seen: Stamp,
}

impl Roster {
    /// What it is kept under in the store.
    pub const NAME: &str = "bluetooth.known";
    /// The most bytes that are kept.
    pub const LONGEST: usize = 1 + MOST * ENTRY;

    pub const fn new() -> Self {
        let mut bytes = [0; _];
        bytes[0] = VERSION;
        Self { bytes, numbers: [0; MOST], count: 0, last: 0 }
    }

    /// What was kept.
    pub fn read(store: &dyn Store) -> Self {
        let mut roster = Self::new();
        let length = kept::read(store, Self::NAME, 0, &mut roster.bytes);
        if length == 0 || roster.bytes[0] != VERSION {
            roster.bytes[0] = VERSION;
            return roster;
        }
        for _ in 0..(length - 1) / ENTRY {
            roster.number_the_next();
            if roster.at(roster.count - 1).is_none() {
                roster.remove(roster.count - 1);
            }
        }
        roster
    }

    /// Nothing is written when it is what was kept last.
    pub fn keep(&self, store: &dyn Store) -> Result<(), Unkept> {
        let bytes = self.bytes.get(..1 + self.count * ENTRY).unwrap_or_default();
        let (mut length, mut is_the_same) = (0, true);
        store.show(Self::NAME, &mut |piece| {
            is_the_same &= bytes.get(length..length + piece.len()) == Some(piece);
            length += piece.len();
        });
        if is_the_same && length == bytes.len() {
            return Ok(());
        }
        kept::keep(store, Self::NAME, &[bytes])
    }

    /// One of them, from the one that was let in first.
    #[inline(never)]
    pub fn at(&self, at: usize) -> Option<Known> {
        let entries = self.bytes[1..].as_chunks().0.get(..self.count)?;
        let [book, kind, a, b, c, d, e, f, low, high, month, day, hour, minute, second] = *entries.get(at)?;
        Some(Known {
            number: (*self.numbers.get(at)?).into(),
            book: *Book::ALL.get(usize::from(book))?,
            device: Device { address: Address([a, b, c, d, e, f]), kind },
            seen: Stamp { year: u16::from_le_bytes([low, high]), month, day, hour, minute, second },
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = Known> {
        (0..self.count).filter_map(|at| self.at(at))
    }

    pub fn get(&self, number: u32) -> Option<Known> {
        self.iter().find(|known| known.number == number)
    }

    /// Takes over what the second core says of an open book, and gives the number of the device that is there now.
    ///
    /// A phone often shows a passing address, and is in the book under another. It is found all the same when it is the
    /// only new one, because it paired just now, or the only one. None when it could be another.
    pub fn update(&mut self, book: Book, devices: Devices<'_>, there: Option<Device>, now: Stamp) -> Option<u32> {
        let mut at = 0;
        while let Some(known) = self.at(at) {
            if known.book == book && !devices.has(known.device) {
                self.remove(at);
            } else {
                at += 1;
            }
        }
        let (mut newest, mut news) = (None, 0);
        for device in devices {
            if !self.iter().any(|known| known.book == book && known.device == device) {
                newest = Some(self.add(book, device, now));
                news += 1;
            }
        }
        let there = there?;
        let (mut alone, mut count) = (None, 0);
        for known in self.iter().filter(|known| known.book == book) {
            if known.device == there {
                return Some(known.number);
            }
            (alone, count) = (Some(known.number), count + 1);
        }
        newest.filter(|_| news == 1).or(alone.filter(|_| count == 1))
    }

    /// It is here now, or was until now.
    pub fn see(&mut self, number: u32, now: Stamp) {
        if let Some(at) = self.place(number) {
            self.bytes[1 + at * ENTRY..][ENTRY - SEEN..ENTRY].copy_from_slice(&bytes_of(now));
        }
    }

    /// It is paired no more.
    pub fn forget(&mut self, number: u32) {
        if let Some(at) = self.place(number) {
            self.remove(at);
        }
    }

    fn place(&self, number: u32) -> Option<usize> {
        self.numbers.iter().take(self.count).position(|known| u32::from(*known) == number)
    }

    pub const fn clear(&mut self) {
        self.count = 0;
    }

    fn add(&mut self, book: Book, Device { address: Address(address), kind }: Device, seen: Stamp) -> u32 {
        if self.count == MOST {
            // It is still paired. The person sees the later ones.
            self.remove(0);
        }
        let entry = &mut self.bytes[1 + self.count * ENTRY..][..ENTRY];
        (entry[0], entry[1]) = (book as u8, kind);
        entry[2..8].copy_from_slice(&address);
        entry[8..].copy_from_slice(&bytes_of(seen));
        self.number_the_next()
    }

    /// The entry after the last one is there.
    fn number_the_next(&mut self) -> u32 {
        self.last += 1;
        self.numbers[self.count] = self.last;
        self.count += 1;
        self.last.into()
    }

    /// Those that are left keep their order.
    fn remove(&mut self, at: usize) {
        self.bytes.copy_within(1 + (at + 1) * ENTRY.., 1 + at * ENTRY);
        self.numbers.copy_within(at + 1.., at);
        self.count -= 1;
    }
}

impl Default for Roster {
    fn default() -> Self {
        Self::new()
    }
}

fn bytes_of(Stamp { year, month, day, hour, minute, second }: Stamp) -> [u8; SEEN] {
    let [low, high] = year.to_le_bytes();
    [low, high, month, day, hour, minute, second]
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn device(last: u8, kind: u8) -> Device {
        Device { address: Address([1, 2, 3, 4, 5, last]), kind }
    }

    /// A phone with a passing address.
    const SOMEBODY: Option<Device> = Some(device(99, 3));

    /// As the second core says them.
    fn said<const N: usize>(devices: [Device; N]) -> [[u8; Devices::EACH]; N] {
        devices.map(|Device { address, kind }| {
            let [a, b, c, d, e, f] = address.reversed();
            [kind, a, b, c, d, e, f]
        })
    }

    #[test]
    fn a_phone_is_found_behind_a_passing_address_when_it_can_be_no_other() {
        let now = Stamp::EARLIEST;
        let (first, second, third) = (device(1, 0), device(2, 1), device(3, 0));
        let mut roster = Roster::new();
        assert_eq!(roster.update(Book::Remote, Devices(said([first]).as_flattened()), None, now), None);
        assert_eq!(
            roster.update(Book::Phones, Devices(said([first, second]).as_flattened()), SOMEBODY, now),
            None,
            "either of the two"
        );
        assert_eq!(
            roster.update(Book::Phones, Devices(said([first, second]).as_flattened()), Some(second), now),
            Some(3)
        );
        assert_eq!(
            roster.update(Book::Phones, Devices(said([first, second, third]).as_flattened()), SOMEBODY, now),
            Some(4),
            "it paired just now"
        );
        assert_eq!(
            roster.update(Book::Phones, Devices(said([second]).as_flattened()), SOMEBODY, now),
            Some(3),
            "there is no other"
        );
        assert!(roster.iter().map(|known| known.number).eq([1, 3]), "the other book stays as it is");
    }

    #[test]
    fn who_paired_is_known_after_a_restart() {
        let store = oxiflipper_pretend::Device::new().store;
        let now = Stamp { year: 2026, month: 12, day: 26, hour: 23, minute: 59, second: 58 };
        let mut roster = Roster::read(&store);
        roster.update(Book::Phones, Devices(said([device(1, 0), device(2, 1)]).as_flattened()), None, Stamp::EARLIEST);
        roster.see(2, now);
        roster.keep(&store).expect("room");
        assert!(Roster::read(&store).iter().eq(roster.iter()));
    }
}
