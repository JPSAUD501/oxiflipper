// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use oxiflipper_ports::Store;
use oxiflipper_storage::Error;

/// How often the lists of what the person allowed were written. The device keeps it on itself, where nothing that writes on
/// the card gets at it.
pub struct Tally<'a> {
    store: &'a dyn Store,
    secret: [u8; 32],
    books: Cell<Books>,
}

/// One file with what the person allowed, by a number of its own, and how often it was written. A person with several cards
/// has one on each.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) struct Book {
    /// 0 is that there is none.
    pub number: u32,
    pub written: u32,
}

/// Those of the last cards. On one that is not among them any more the person is asked again.
type Books = [Book; 4];

impl<'a> Tally<'a> {
    /// What the store has it under, and how long it is.
    pub const NAME: &'static str = "mods";
    pub const LENGTH: usize = 4 * 8;

    /// `secret` seals the lists: [`Secret::list_key`](crate::Secret::list_key). With another one, all that the person allowed
    /// is asked again.
    pub fn open(store: &'a dyn Store, secret: [u8; 32]) -> Self {
        let (mut kept, mut length) = ([0; Self::LENGTH], 0);
        store.show(Self::NAME, &mut |part| {
            if let Some(place) = kept.get_mut(length..length + part.len()) {
                place.copy_from_slice(part);
            }
            length += part.len();
        });
        if length != Self::LENGTH {
            kept = [0; Self::LENGTH];
        }
        let mut numbers = kept.as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes));
        let mut number = || numbers.next().unwrap_or_default();
        let books = core::array::from_fn(|_| Book { number: number(), written: number() });
        Self { store, secret, books: Cell::new(books) }
    }

    pub(super) const fn secret(&self) -> &[u8; 32] {
        &self.secret
    }

    pub(super) fn books(&self) -> Books {
        self.books.get()
    }

    /// It takes the place that it has, or that of the oldest.
    pub(super) fn keep(&self, book: Book) -> Result<(), Error> {
        let mut books = self.books.get();
        let place = books.iter().position(|other| other.number == book.number);
        let oldest = books.iter().enumerate().min_by_key(|(_, other)| other.number).map(|(at, _)| at);
        if let Some(at) = place.or(oldest) {
            books[at] = book;
        }
        self.write(books)?;
        self.books.set(books);
        Ok(())
    }

    fn write(&self, books: Books) -> Result<(), Error> {
        let mut bytes = books.iter().flat_map(|book| [book.number, book.written]).flat_map(u32::to_le_bytes);
        let fill = &mut |room: &mut [u8]| room.iter_mut().zip(&mut bytes).map(|(to, byte)| *to = byte).count();
        self.store.keep(Self::NAME, fill).map_err(|_| Error::Full)
    }
}
