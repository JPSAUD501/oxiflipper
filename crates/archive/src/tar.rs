// SPDX-License-Identifier: GPL-3.0-only

use core::{ops::Range, str};

use crate::Damaged;

/// The size of everything in an archive is a multiple of this.
const BLOCK: usize = 512;
/// The longest name that has a place in an archive: its two parts, and what goes between them.
const LONGEST: usize = 155 + 1 + 100;

/// What an archive has next. A name is a path inside of the folder where the archive goes, and never one that leads out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event<'a> {
    /// The empty name is the folder where all of it goes.
    Folder(&'a str),
    File(&'a str, u64),
    /// More of the last file.
    Bytes(&'a [u8]),
    /// The last file is whole.
    End,
}

/// An [`Event`] without its name and its bytes.
pub(crate) enum Found {
    Folder,
    File(u64),
    Bytes,
    End,
}

/// Reads an archive that is not packed, as it comes: files and folders with short names, as Momentum and its tools make
/// them.
pub struct Tar {
    head: [u8; BLOCK],
    count: usize,
    /// The name of the last file or folder, with [`LONGEST`] letters at most.
    name: [u8; LONGEST],
    /// Where in it the name is, without what tools put around it.
    shown: Range<usize>,
    part: TarPart,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TarPart {
    Head,
    /// So much of a file is still to come, and then what fills its last block.
    Bytes(u64, usize),
    Filling(usize),
    /// A block of zeros came, which is the end.
    Over,
}

impl Default for Tar {
    fn default() -> Self {
        Self::new()
    }
}

impl Tar {
    pub const fn new() -> Self {
        Self { head: [0; BLOCK], count: 0, name: [0; LONGEST], shown: 0..0, part: TarPart::Head }
    }

    /// Takes from the start of `input` what it needs for the next event. When there is none, it took everything.
    pub fn next<'t, 'i: 't>(&'t mut self, input: &mut &'i [u8]) -> Result<Option<Event<'t>>, Damaged> {
        let bytes = *input;
        let found = self.step(input)?;
        let taken = &bytes[..bytes.len() - input.len()];
        Ok(found.map(|found| self.event(found, taken)))
    }

    /// The bytes are those that [`step`](Self::step) took for it.
    pub(crate) fn event<'t>(&'t self, found: Found, bytes: &'t [u8]) -> Event<'t> {
        // It was a text before it was put there.
        let name = str::from_utf8(&self.name[self.shown.clone()]).unwrap_or_default();
        match found {
            Found::Folder => Event::Folder(name),
            Found::File(size) => Event::File(name, size),
            Found::Bytes => Event::Bytes(bytes),
            Found::End => Event::End,
        }
    }

    /// For [`Found::Bytes`] it takes those, and nothing else.
    pub(crate) fn step(&mut self, input: &mut &[u8]) -> Result<Option<Found>, Damaged> {
        loop {
            match self.part {
                TarPart::Bytes(0, filling) => {
                    self.part = TarPart::Filling(filling);
                    return Ok(Some(Found::End));
                }
                _ if input.is_empty() => return Ok(None),
                TarPart::Bytes(left, filling) => {
                    let count = usize::try_from(left).unwrap_or(usize::MAX).min(input.len());
                    *input = &input[count..];
                    self.part = TarPart::Bytes(left - count as u64, filling);
                    return Ok(Some(Found::Bytes));
                }
                TarPart::Filling(left) => {
                    let count = left.min(input.len());
                    *input = &input[count..];
                    self.part = if count == left { TarPart::Head } else { TarPart::Filling(left - count) };
                }
                TarPart::Over => {
                    *input = &[];
                    return Ok(None);
                }
                TarPart::Head => {
                    let count = (BLOCK - self.count).min(input.len());
                    let (now, later) = input.split_at(count);
                    self.head[self.count..self.count + count].copy_from_slice(now);
                    *input = later;
                    self.count += count;
                    if self.count < BLOCK {
                        return Ok(None);
                    }
                    self.count = 0;
                    if self.head.iter().all(|byte| *byte == 0) {
                        self.part = TarPart::Over;
                        continue;
                    }
                    let Some(size) = self.parse()? else { return Ok(Some(Found::Folder)) };
                    self.part = TarPart::Bytes(size, filling(size).len());
                    return Ok(Some(Found::File(size)));
                }
            }
        }
    }

    /// Nothing more comes. Says whether that was all of it.
    pub fn finish(&self) -> Result<(), Damaged> {
        if self.part == TarPart::Over { Ok(()) } else { Err(Damaged) }
    }

    /// Keeps the name, and gives the size, which only a file has.
    fn parse(&mut self) -> Result<Option<u64>, Damaged> {
        const PREFIX: usize = 345;
        let head = &self.head;
        let sum: u64 =
            head.iter().enumerate().map(|(at, byte)| if SUM.contains(&at) { 32 } else { u64::from(*byte) }).sum();
        if number(&head[SUM])? != sum {
            return Err(Damaged);
        }
        let part = |from: usize, room: usize| {
            let bytes = &head[from..from + room];
            &bytes[..bytes.iter().position(|byte| *byte == 0).unwrap_or(room)]
        };
        let prefix = if &head[257..262] == b"ustar" { part(PREFIX, 155) } else { &[] };
        let mut length = 0;
        for bytes in [prefix, if prefix.is_empty() { &[][..] } else { b"/" }, part(0, 100)] {
            self.name[length..length + bytes.len()].copy_from_slice(bytes);
            length += bytes.len();
        }
        let is_folder = match head[156] {
            0 | b'0' => false,
            b'5' => true,
            // A link, or a name in a form that none of the tools uses.
            _ => return Err(Damaged),
        };
        let size = if is_folder { None } else { Some(number(&head[124..136])?) };
        let name = str::from_utf8(&self.name[..length]).map_err(|_| Damaged)?;
        self.shown = inside(name, is_folder)?;
        Ok(size)
    }
}

/// Where the name is in this one, without what tools put around it. One that would lead out of the folder, or that no
/// card can have, is an error.
fn inside(name: &str, is_folder: bool) -> Result<Range<usize>, Damaged> {
    if is_folder && matches!(name, "/" | "." | "./") {
        return Ok(0..0);
    }
    let start = if name.starts_with("./") { 2 } else { 0 };
    let name = name[start..].trim_end_matches('/');
    let is_fine = |part: &str| {
        !matches!(part, "" | "." | "..")
            && !part
                .chars()
                .any(|letter| letter.is_control() || matches!(letter, '"' | '*' | ':' | '<' | '>' | '?' | '\\' | '|'))
            && !part.ends_with(['.', ' '])
    };
    let is_whole = is_folder && name.is_empty() || name.split('/').all(is_fine);
    if is_whole { Ok(start..start + name.len()) } else { Err(Damaged) }
}

const SUM: core::ops::Range<usize> = 148..156;

/// Numbers are text, with base 8.
fn number(bytes: &[u8]) -> Result<u64, Damaged> {
    let text = str::from_utf8(bytes).map_err(|_| Damaged)?;
    let text = text.trim_matches(['\0', ' ']);
    if text.is_empty() { Ok(0) } else { u64::from_str_radix(text, 8).map_err(|_| Damaged) }
}

/// What comes in an archive before a file, or in the place of a folder, which has no size. After the file comes its
/// [`filling`], and after the last one [`END`].
///
/// None is a name of 100 bytes or more. There is a place for longer ones, and Momentum does not look there: it would
/// unpack the file under half of its name (**Read** in its `microtar.c`). Of one with 100 it loses the last.
pub fn header(name: &str, size: Option<u64>) -> Option<[u8; BLOCK]> {
    let mut head = [0; BLOCK];
    let mut put = |at: usize, room: usize, bytes: &[u8]| {
        head[at..at + room].get_mut(..bytes.len()).map(|place| place.copy_from_slice(bytes))
    };
    put(0, 99, name.as_bytes())?;
    put(100, 8, if size.is_some() { b"0000644\0" } else { b"0000755\0" })?;
    put(108, 8, b"0000000\0")?;
    put(116, 8, b"0000000\0")?;
    put(124, 12, &octal::<12>(size.unwrap_or(0))?)?;
    put(136, 12, &octal::<12>(0)?)?;
    put(156, 1, if size.is_some() { b"0" } else { b"5" })?;
    put(257, 8, b"ustar\x0000")?;
    let sum = head.iter().map(|byte| u64::from(*byte)).sum::<u64>() + SUM.len() as u64 * 32;
    head[SUM.start..SUM.start + 7].copy_from_slice(&octal::<7>(sum)?);
    head[SUM.end - 1] = b' ';
    Some(head)
}

/// What comes after a file of this size.
pub const fn filling(size: u64) -> &'static [u8] {
    let count = size.next_multiple_of(BLOCK as u64) - size;
    END.split_at(count as usize).0
}

/// What comes at the end of an archive.
pub const END: [u8; 2 * BLOCK] = [0; 2 * BLOCK];

fn octal<const ROOM: usize>(mut number: u64) -> Option<[u8; ROOM]> {
    let mut text = [0; ROOM];
    for digit in text[..ROOM - 1].iter_mut().rev() {
        *digit = b'0' + (number % 8) as u8;
        number /= 8;
    }
    (number == 0).then_some(text)
}
