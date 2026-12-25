// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Entry, Over, Trouble};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

/// What an app asks for while it works, and waits for. A name is as [`Files`](oxiflipper_kit::Files) has it. A new area
/// brings a new case, and [`VERSION`](crate::VERSION) goes up with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request<'a> {
    /// What is in a folder, from the entry with this number on. The answer has [`entries`].
    List {
        folder: &'a str,
        from: u16,
    },
    /// The bytes from here on, and at most so many. None is the end.
    Read {
        name: &'a str,
        from: u32,
        most: u16,
    },
    /// Begins to save. Only [`Request::Piece`] and [`Request::Keep`] may come after it, until it is kept or there is a
    /// trouble.
    Save {
        name: &'a str,
        over: Over,
    },
    Piece(&'a [u8]),
    /// That was all of it.
    Keep,
    Rename {
        name: &'a str,
        to: &'a str,
    },
    Delete {
        name: &'a str,
    },
}

/// How the answer to each of them starts.
pub type Reply = Result<(), Trouble>;

crosses_as!(Request<'a> {
    0 => List { folder, from },
    1 => Read { name, from, most },
    2 => Save { name, over },
    3 => Piece(bytes),
    4 => Keep,
    5 => Rename { name, to },
    6 => Delete { name },
});

crosses_as!(Over { 0 => Nothing, 1 => Itself });

crosses_as!(Trouble {
    0 => NoCard,
    1 => Full,
    2 => Taken,
    3 => Gone,
    4 => Protected,
    5 => BadName,
    6 => Damaged,
});

crosses_whole!(Entry<'a> { name, is_folder, size });

pub fn put_reply(to: &mut Writer<'_>, reply: Reply) {
    to.put(reply.err());
}

pub fn read_reply(from: &mut Reader<'_>) -> Result<Reply, Bad> {
    Ok(from.take::<Option<Trouble>>()?.map_or(Ok(()), Err))
}

/// Whether there was room for it.
pub fn put_entry(to: &mut Writer<'_>, entry: Entry<'_>) -> bool {
    to.try_to(|to| entry.write(to))
}

/// What a [`Request::List`] found, after its reply and a byte that says whether that was all.
pub fn entries<'a>(from: &mut Reader<'a>) -> impl Iterator<Item = Result<Entry<'a>, Bad>> {
    core::iter::from_fn(|| (!from.rest().is_empty()).then(|| from.take()))
}
