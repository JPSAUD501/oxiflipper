// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use miniz_oxide::inflate::core::DecompressorOxide;

use crate::{Damaged, Event, Heatshrink, Tar, Tokens, gzip::Gzip};

/// How far back the packing of an archive can copy from.
pub const WINDOW: usize = 32 * 1024;
/// The most that comes out at once, so that a file is written while the next bytes come.
const AT_ONCE: usize = 8 * 1024;

/// What an [`Unpacker`] needs, about 42 KB. All of it is zeros before it is used, so a `static` with one takes no place in
/// a program.
pub struct Memory {
    /// What was unpacked last. Both formats copy from it, and gzip up to 32 KB back.
    window: [u8; WINDOW],
    inflate: Inflate,
}

#[repr(u8)]
#[allow(clippy::large_enum_variant, reason = "there is one, and it has its place from the start")]
enum Inflate {
    Later = 0,
    Now(DecompressorOxide),
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

impl Memory {
    pub const fn new() -> Self {
        Self { window: [0; WINDOW], inflate: Inflate::Later }
    }

    /// Without this it is done when the first archive comes, and takes 10 KB of the stack while there is less left.
    pub fn prepare(&mut self) {
        self.inflate.get();
    }

    /// For something else, between two archives.
    pub const fn window(&mut self) -> &mut [u8; WINDOW] {
        &mut self.window
    }
}

impl Inflate {
    /// Not a part of who calls it, because 10 KB are on the stack while this runs.
    #[inline(never)]
    fn get(&mut self) -> &mut DecompressorOxide {
        if let Self::Later = self {
            *self = Self::Now(DecompressorOxide::new());
        }
        match self {
            Self::Now(inflate) => inflate,
            Self::Later => unreachable!("it was just made"),
        }
    }
}

/// Unpacks a file as it comes. Its name says how it was packed, as in Momentum: `.ths`, `.tgz`, `.tar.gz`, or not at all.
pub struct Unpacker {
    packing: Packing,
    /// Where the next byte goes in the window.
    at: usize,
}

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
        let packing = if name.ends_with(".ths") {
            Packing::HeatshrinkHead([0; HEAD], 0)
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Packing::Gzip(Gzip::new())
        } else {
            Packing::Nothing
        };
        Self { packing, at: 0 }
    }

    /// Takes from the start of `input` what it needs for the next bytes. When it gives none, it took everything. The
    /// memory is the same one until the end.
    pub fn next<'m>(&mut self, input: &mut &[u8], memory: &'m mut Memory) -> Result<&'m [u8], Damaged> {
        let new = self.step(input, memory)?;
        Ok(&memory.window[new])
    }

    /// Where the new bytes are in the window.
    fn step(&mut self, input: &mut &[u8], memory: &mut Memory) -> Result<Range<usize>, Damaged> {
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
        let (at, window) = (self.at, &mut memory.window);
        let count = match &mut self.packing {
            Packing::Nothing => {
                let (now, later) = input.split_at(input.len().min(AT_ONCE).min(WINDOW - at));
                window[at..at + now.len()].copy_from_slice(now);
                *input = later;
                now.len()
            }
            Packing::Gzip(gzip) => gzip.next(input, window, at, memory.inflate.get())?,
            Packing::Heatshrink(stream) => return stream.step(input, window, AT_ONCE),
            Packing::HeatshrinkHead(..) => 0,
        };
        self.at = (at + count) % WINDOW;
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
/// # use oxiflipper_archive::{Archive, Damaged, END, Event, Memory, filling, header};
/// # let file = [&header("hi.txt", Some(5)).unwrap()[..], b"hello", filling(5), &END].concat();
/// let (mut archive, mut memory) = (Archive::new("some.tar"), Box::new(Memory::new()));
/// # let mut text = Vec::<u8>::new();
/// for mut piece in file.chunks(100) {
///     while let Some(event) = archive.next(&mut piece, &mut memory)? {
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

impl Archive {
    pub fn new(name: &str) -> Self {
        Self { unpacker: Unpacker::new(name), tar: Tar::new(), unread: 0..0 }
    }

    /// Takes from the start of `input` what it needs for the next event. When there is none, it took everything. The
    /// memory is the same one until the end.
    pub fn next<'a>(&'a mut self, input: &mut &[u8], memory: &'a mut Memory) -> Result<Option<Event<'a>>, Damaged> {
        loop {
            let from = self.unread.start;
            let mut bytes = &memory.window[self.unread.clone()];
            let found = self.tar.step(&mut bytes)?;
            self.unread.start = self.unread.end - bytes.len();
            if let Some(found) = found {
                return Ok(Some(self.tar.event(found, &memory.window[from..self.unread.start])));
            }
            self.unread = self.unpacker.step(input, memory)?;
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
