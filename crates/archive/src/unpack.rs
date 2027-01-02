// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::{Damaged, Event, Heatshrink, Tar, Tokens, gzip::Gzip};

/// How far back the packing of an archive can copy from. A window of this size opens every one that there is.
pub const WINDOW: usize = 32 * 1024;
/// The most that comes out at once, so that a file is written while the next bytes come.
const AT_ONCE: usize = 8 * 1024;

/// Unpacks a file as it comes. Its name says how it was packed, as in Momentum: `.ths`, `.tgz`, `.tar.gz`, or not at all.
///
/// The window is where the bytes come out. Both packings copy from what is in it, so it is the same one until the end, and
/// what was in it before does not matter. What is not packed can do with any size, and so can what was packed with a
/// smaller one. A copy from further back than the window goes is [`Damaged`].
pub struct Unpacker {
    packing: Packing,
    /// Where the next byte goes in the window.
    at: usize,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and an app has only one")]
enum Packing {
    Nothing,
    Gzip(Gzip),
    /// What comes before the stream, and how much of it came.
    HeatshrinkHead([u8; HEAD], usize),
    Heatshrink(Heatshrink),
}

/// **Read** in upstream's `lib/toolbox/tar/tar_archive.c`: the mark, version 1, and the two sizes in bits.
const HEAD: usize = 7;
const MARK: [u8; HEAD - 2] = [0x48, 0x53, 0x44, 0x53, 1];

impl Unpacker {
    pub fn new(name: &str) -> Self {
        let mut new = Self { packing: Packing::Nothing, at: 0 };
        new.begin(name);
        new
    }

    /// Begins with another file. Whoever has one in its place calls this, and then no second one goes over the stack: each
    /// has more than a kilobyte.
    #[inline(never)]
    pub fn begin(&mut self, name: &str) {
        self.at = 0;
        if name.ends_with(".ths") {
            self.packing = Packing::HeatshrinkHead([0; HEAD], 0);
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            self.packing = Packing::Gzip(Gzip::new());
        } else {
            self.packing = Packing::Nothing;
        }
    }

    /// Takes from the start of `input` what it needs for the next bytes. When it gives none, it took everything.
    pub fn next<'w>(&mut self, input: &mut &[u8], window: &'w mut [u8]) -> Result<&'w [u8], Damaged> {
        let new = self.step(input, window)?;
        Ok(&window[new])
    }

    /// As [`Unpacker::next`], and says where the new bytes are in the window, for whoever takes a part of them later.
    pub fn step(&mut self, input: &mut &[u8], window: &mut [u8]) -> Result<Range<usize>, Damaged> {
        if let Packing::HeatshrinkHead(head, count) = &mut self.packing {
            let (now, later) = input.split_at(input.len().min(HEAD - *count));
            head[*count..*count + now.len()].copy_from_slice(now);
            *input = later;
            *count += now.len();
            if *count < HEAD {
                return Ok(0..0);
            }
            let [mark @ .., window, ahead] = *head;
            let tokens = Tokens::new(window, ahead).filter(|_| mark == MARK).ok_or(Damaged)?;
            self.packing = Packing::Heatshrink(Heatshrink::new(tokens));
        }
        let at = self.at;
        if at >= window.len() {
            return Err(Damaged);
        }
        let count = match &mut self.packing {
            Packing::Nothing => {
                let (now, later) = input.split_at(input.len().min(AT_ONCE).min(window.len() - at));
                window[at..at + now.len()].copy_from_slice(now);
                *input = later;
                now.len()
            }
            Packing::Gzip(gzip) => {
                let end = window.len().min(at + AT_ONCE);
                gzip.next(input, window, at, end)?
            }
            Packing::Heatshrink(stream) => return stream.step(input, window, AT_ONCE),
            Packing::HeatshrinkHead(..) => 0,
        };
        self.at = (at + count) % window.len();
        Ok(at..at + count)
    }

    /// Nothing more comes. Says whether that was all of it.
    pub fn finish(&self) -> Result<(), Damaged> {
        match &self.packing {
            Packing::Nothing => Ok(()),
            Packing::Gzip(gzip) => gzip.finish(),
            Packing::Heatshrink(stream) => stream.finish(),
            Packing::HeatshrinkHead(..) => Err(Damaged),
        }
    }
}

/// Reads an archive as it comes, packed as its name says:
///
/// ```
/// # use oxiflipper_archive::{Archive, Damaged, END, Event, WINDOW, filling, header};
/// # let file = [&header("hi.txt", Some(5)).unwrap()[..], b"hello", filling(5), &END].concat();
/// let (mut archive, mut window) = (Archive::new(), vec![0; WINDOW]);
/// archive.begin("some.tar");
/// # let mut text = Vec::<u8>::new();
/// for mut piece in file.chunks(100) {
///     while let Some(event) = archive.next(&mut piece, &mut window)? {
///         match event {
///             Event::Folder(name) => println!("make {name}"),
///             Event::File(name, size) => println!("begin {name}, which will have {size} bytes"),
///             Event::Bytes(bytes) => text.extend(bytes),
///             Event::End => println!("it is whole"),
///         }
///     }
/// }
/// archive.finish()?;
/// # assert_eq!(text, b"hello");
/// # Ok::<(), Damaged>(())
/// ```
pub struct Archive {
    unpacker: Unpacker,
    tar: Tar,
    /// What was unpacked and not read, as a place in the window.
    unread: Range<usize>,
}

impl Default for Archive {
    fn default() -> Self {
        Self::new()
    }
}

impl Archive {
    /// With no file yet. It has two kilobytes, so it is made where it stays, and [`begin`](Self::begin) says what comes.
    pub const fn new() -> Self {
        Self { unpacker: Unpacker { packing: Packing::Nothing, at: 0 }, tar: Tar::new(), unread: 0..0 }
    }

    /// Before the first byte of a file: how it is packed is in its name.
    pub fn begin(&mut self, name: &str) {
        self.unpacker.begin(name);
        self.tar = Tar::new();
        self.unread = 0..0;
    }

    /// Takes from the start of `input` what it needs for the next event. When there is none, it took everything. The
    /// window is as for an [`Unpacker`].
    pub fn next<'a>(&'a mut self, input: &mut &[u8], window: &'a mut [u8]) -> Result<Option<Event<'a>>, Damaged> {
        loop {
            let from = self.unread.start;
            let mut bytes = &window[self.unread.clone()];
            let found = self.tar.step(&mut bytes)?;
            self.unread.start = self.unread.end - bytes.len();
            if let Some(found) = found {
                return Ok(Some(self.tar.event(found, &window[from..self.unread.start])));
            }
            self.unread = self.unpacker.step(input, window)?;
            if self.unread.is_empty() {
                return Ok(None);
            }
        }
    }

    /// Nothing more comes. Says whether that was all of it.
    pub fn finish(&self) -> Result<(), Damaged> {
        self.unpacker.finish().and_then(|()| self.tar.finish())
    }
}
