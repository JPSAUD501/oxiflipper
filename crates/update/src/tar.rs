// SPDX-License-Identifier: GPL-3.0-only

use core::str;

use oxiflipper_rescue::Path;

use crate::Damaged;

/// The size of everything in an archive is a multiple of this.
pub(crate) const BLOCK: usize = 512;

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

/// Reads an archive as it comes: files and folders with short names, as Momentum and its tools make them.
pub struct Tar {
    head: [u8; BLOCK],
    count: usize,
    name: Path,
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
        Self { head: [0; BLOCK], count: 0, name: Path::EMPTY, part: TarPart::Head }
    }

    /// Takes from the start of `input` what it needs for the next event. When there is none, it took everything.
    pub fn next<'t, 'i: 't>(&'t mut self, input: &mut &'i [u8]) -> Result<Option<Event<'t>>, Damaged> {
        loop {
            match self.part {
                TarPart::Bytes(0, filling) => {
                    self.part = TarPart::Filling(filling);
                    return Ok(Some(Event::End));
                }
                _ if input.is_empty() => return Ok(None),
                TarPart::Bytes(left, filling) => {
                    let count = usize::try_from(left).unwrap_or(usize::MAX).min(input.len());
                    let (now, later) = input.split_at(count);
                    *input = later;
                    self.part = TarPart::Bytes(left - count as u64, filling);
                    return Ok(Some(Event::Bytes(now)));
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
                    if self.head == [0; BLOCK] {
                        self.part = TarPart::Over;
                        continue;
                    }
                    let (name, size) = parse(&self.head)?;
                    self.name = name;
                    let Some(size) = size else { return Ok(Some(Event::Folder(&self.name))) };
                    let filling = size.next_multiple_of(BLOCK as u64) - size;
                    self.part = TarPart::Bytes(size, filling as usize);
                    return Ok(Some(Event::File(&self.name, size)));
                }
            }
        }
    }

    /// Nothing more comes. Says whether that was all of it.
    pub fn finish(&self) -> Result<(), Damaged> {
        if self.part == TarPart::Over { Ok(()) } else { Err(Damaged) }
    }
}

/// The name and the size, which only a file has.
fn parse(head: &[u8; BLOCK]) -> Result<(Path, Option<u64>), Damaged> {
    const PREFIX: usize = 345;
    let sum: u64 =
        head.iter().enumerate().map(|(at, byte)| if SUM.contains(&at) { 32 } else { u64::from(*byte) }).sum();
    if number(&head[SUM])? != sum {
        return Err(Damaged);
    }
    let text = |bytes: &'_ [u8]| -> Result<usize, Damaged> {
        let length = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
        str::from_utf8(&bytes[..length]).map(str::len).map_err(|_| Damaged)
    };
    let part = |from: usize, room: usize| {
        let bytes = &head[from..from + room];
        text(bytes).and_then(|length| str::from_utf8(&bytes[..length]).map_err(|_| Damaged))
    };
    let prefix = if &head[257..262] == b"ustar" { part(PREFIX, 155)? } else { "" };
    let name = Path::of(&[prefix, if prefix.is_empty() { "" } else { "/" }, part(0, 100)?]).ok_or(Damaged)?;
    let is_folder = match head[156] {
        0 | b'0' => false,
        b'5' => true,
        // A link, or a name in a form that none of the tools uses.
        _ => return Err(Damaged),
    };
    let size = if is_folder { None } else { Some(number(&head[124..136])?) };
    Ok((inside(&name, is_folder)?, size))
}

/// A name without what tools put around it. One that would lead out of the folder, or that no card can have, is an error.
fn inside(name: &str, is_folder: bool) -> Result<Path, Damaged> {
    let name = if is_folder && (name == "/" || name == "." || name == "./") {
        ""
    } else {
        name.strip_prefix("./").unwrap_or(name).trim_end_matches('/')
    };
    let is_fine = |part: &str| {
        !matches!(part, "" | "." | "..")
            && !part
                .chars()
                .any(|letter| letter.is_control() || matches!(letter, '"' | '*' | ':' | '<' | '>' | '?' | '\\' | '|'))
            && !part.ends_with(['.', ' '])
    };
    if is_folder && name.is_empty() || name.split('/').all(is_fine) {
        Path::of(&[name]).ok_or(Damaged)
    } else {
        Err(Damaged)
    }
}

const SUM: core::ops::Range<usize> = 148..156;

/// Numbers are text, with base 8.
fn number(bytes: &[u8]) -> Result<u64, Damaged> {
    let text = str::from_utf8(bytes).map_err(|_| Damaged)?;
    let text = text.trim_matches(['\0', ' ']);
    if text.is_empty() { Ok(0) } else { u64::from_str_radix(text, 8).map_err(|_| Damaged) }
}

/// What comes in an archive before a file. None when the name does not fit. After the file, zeros fill its last block,
/// and after the last one come two blocks of them.
pub fn header(name: &str, size: Option<u64>) -> Option<[u8; BLOCK]> {
    let mut head = [0; BLOCK];
    let mut put = |at: usize, room: usize, bytes: &[u8]| {
        head[at..at + room].get_mut(..bytes.len()).map(|place| place.copy_from_slice(bytes))
    };
    put(0, 100, name.as_bytes())?;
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

fn octal<const ROOM: usize>(mut number: u64) -> Option<[u8; ROOM]> {
    let mut text = [0; ROOM];
    for digit in text[..ROOM - 1].iter_mut().rev() {
        *digit = b'0' + (number % 8) as u8;
        number /= 8;
    }
    (number == 0).then_some(text)
}
