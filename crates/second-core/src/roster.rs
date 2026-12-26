// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Address;
use oxiflipper_ports::{Store, Unkept};
use oxiflipper_storage::Stamp;

use crate::{Book, Device};

const VERSION: u8 = 1;
/// The book, the kind and the bytes of the address, and the time.
const ENTRY: usize = 1 + 1 + 6 + 7;
/// As many as one answer of the second core can have.
const MOST: usize = 32;

/// The devices that paired, of all books. Only the second core can read a book, and only the one that is open. So this
/// is what the person sees of the others.
#[derive(Clone, Debug)]
pub struct Roster {
    known: [Option<Known>; MOST],
    /// The last number that was given.
    numbers: u32,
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
        Self { known: [None; MOST], numbers: 0 }
    }

    /// What was kept.
    pub fn read(store: &dyn Store) -> Self {
        let mut bytes = [0; Self::LONGEST];
        let mut length = 0;
        store.show(Self::NAME, &mut |piece| {
            let room = bytes.get_mut(length..).unwrap_or_default();
            length += room.iter_mut().zip(piece).map(|(to, from)| *to = *from).count();
        });
        let mut roster = Self::new();
        if let Some((&VERSION, entries)) = bytes[..length].split_first() {
            for (book, device, seen) in entries.as_chunks().0.iter().filter_map(read_entry) {
                roster.add(book, device, seen);
            }
        }
        roster
    }

    /// Nothing is written when it is what was kept last.
    pub fn keep(&self, store: &dyn Store) -> Result<(), Unkept> {
        let bytes = || [VERSION].into_iter().chain(self.iter().flat_map(entry));
        let (mut left, mut is_the_same) = (bytes(), true);
        store.show(Self::NAME, &mut |piece| is_the_same &= piece.iter().all(|byte| left.next() == Some(*byte)));
        if is_the_same && left.next().is_none() {
            return Ok(());
        }
        let mut bytes = bytes();
        store.keep(Self::NAME, &mut |room| room.iter_mut().zip(&mut bytes).map(|(to, from)| *to = from).count())
    }

    /// From the one that was let in first.
    pub fn iter(&self) -> impl Iterator<Item = &Known> {
        self.known.iter().flatten()
    }

    pub fn get(&self, number: u32) -> Option<&Known> {
        self.iter().find(|known| known.number == number)
    }

    /// Takes over what the second core says of an open book, and gives the number of the device that is there now.
    ///
    /// A phone often shows a passing address, and is in the book under another. It is found all the same when it is the
    /// only new one, because it paired just now, or the only one. None when it could be another.
    pub fn update(&mut self, book: Book, devices: &[Option<Device>], there: Option<Device>, now: Stamp) -> Option<u32> {
        for place in &mut self.known {
            place.take_if(|known| known.book == book && !devices.contains(&Some(known.device)));
        }
        self.close_up();
        let (mut newest, mut news) = (None, 0);
        for device in devices.iter().flatten() {
            if !self.iter().any(|known| known.book == book && known.device == *device) {
                newest = self.add(book, *device, now);
                news += 1;
            }
        }
        let there = there?;
        let of_the_book = || self.iter().filter(|known| known.book == book);
        let itself = of_the_book().find(|known| known.device == there).map(|known| known.number);
        let alone = of_the_book().next().filter(|_| of_the_book().count() == 1).map(|known| known.number);
        itself.or(newest.filter(|_| news == 1)).or(alone)
    }

    /// It is here now, or was until now.
    pub fn see(&mut self, number: u32, now: Stamp) {
        if let Some(known) = self.known.iter_mut().flatten().find(|known| known.number == number) {
            known.seen = now;
        }
    }

    pub const fn clear(&mut self) {
        self.known = [None; MOST];
    }

    fn add(&mut self, book: Book, device: Device, seen: Stamp) -> Option<u32> {
        if self.known.iter().all(Option::is_some)
            && let [first, ..] = &mut self.known
        {
            // It is still paired. The person sees the later ones.
            *first = None;
            self.close_up();
        }
        let place = self.known.iter_mut().find(|place| place.is_none())?;
        self.numbers += 1;
        *place = Some(Known { number: self.numbers, book, device, seen });
        Some(self.numbers)
    }

    /// Those that are left keep their order.
    fn close_up(&mut self) {
        let mut left = self.known.into_iter().flatten();
        self.known = core::array::from_fn(|_| left.next());
    }
}

impl Default for Roster {
    fn default() -> Self {
        Self::new()
    }
}

fn entry(known: &Known) -> [u8; ENTRY] {
    let Known { book, device: Device { address: Address([a, b, c, d, e, f]), kind }, seen, .. } = *known;
    let Stamp { year, month, day, hour, minute, second } = seen;
    let [low, high] = year.to_le_bytes();
    [book as u8, kind, a, b, c, d, e, f, low, high, month, day, hour, minute, second]
}

fn read_entry(entry: &[u8; ENTRY]) -> Option<(Book, Device, Stamp)> {
    let [book, kind, a, b, c, d, e, f, low, high, month, day, hour, minute, second] = *entry;
    let book = Book::ALL.into_iter().find(|known| *known as u8 == book)?;
    let seen = Stamp { year: u16::from_le_bytes([low, high]), month, day, hour, minute, second };
    Some((book, Device { address: Address([a, b, c, d, e, f]), kind }, seen))
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn device(last: u8, kind: u8) -> Device {
        Device { address: Address([1, 2, 3, 4, 5, last]), kind }
    }

    /// A phone with a passing address.
    const SOMEBODY: Option<Device> = Some(device(99, 3));

    #[test]
    fn a_phone_is_found_behind_a_passing_address_when_it_can_be_no_other() {
        let now = Stamp::EARLIEST;
        let (first, second, third) = (device(1, 0), device(2, 1), device(3, 0));
        let mut roster = Roster::new();
        assert_eq!(roster.update(Book::Remote, &[Some(first)], None, now), None);
        assert_eq!(roster.update(Book::Phones, &[Some(first), Some(second)], SOMEBODY, now), None, "either of the two");
        assert_eq!(roster.update(Book::Phones, &[Some(first), Some(second)], Some(second), now), Some(3));
        assert_eq!(
            roster.update(Book::Phones, &[Some(first), Some(second), Some(third)], SOMEBODY, now),
            Some(4),
            "it paired just now"
        );
        assert_eq!(roster.update(Book::Phones, &[None, Some(second)], SOMEBODY, now), Some(3), "there is no other");
        assert!(roster.iter().map(|known| known.number).eq([1, 3]), "the other book stays as it is");
    }

    #[test]
    fn who_paired_is_known_after_a_restart() {
        let store = oxiflipper_pretend::Device::new().store;
        let now = Stamp { year: 2026, month: 12, day: 26, hour: 23, minute: 59, second: 58 };
        let mut roster = Roster::read(&store);
        roster.update(Book::Phones, &[Some(device(1, 0)), Some(device(2, 1))], None, Stamp::EARLIEST);
        roster.see(2, now);
        roster.keep(&store).expect("room");
        assert!(Roster::read(&store).iter().eq(roster.iter()));
    }
}
