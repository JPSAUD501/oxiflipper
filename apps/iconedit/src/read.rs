// SPDX-License-Identifier: GPL-3.0-only

//! Opens a file as a picture. What is in it says of which kind it is, and not the end of its name.

use core::iter::Peekable;

use oxiflipper_archive::expand;
use oxiflipper_design::{Line, cut};
use oxiflipper_kit::{Files, Trouble, file_named};

use crate::{
    album::{Album, FIRST_RATE, LONGEST_SIDE, RATES, Size, trim},
    png::{self, Rule, SIGNATURE},
    store::{Format, SPEED},
};

/// Why a file is not opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Card(Trouble),
    OtherKind,
    Damaged,
    TooLarge,
    /// It may fit when there is nothing else in the album.
    NoRoom,
}

impl From<Trouble> for Fault {
    fn from(trouble: Trouble) -> Self {
        Self::Card(trouble)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Opened {
    pub format: Format,
    /// It is a folder with a file for each frame.
    pub is_folder: bool,
    /// All that the file should have was there.
    pub is_whole: bool,
    /// It has the name that a save would give it.
    pub is_ours: bool,
}

/// What is at the start of [`Album::free`] now.
struct Found {
    opened: Opened,
    size: Size,
    count: u16,
    open: u16,
    rate: u8,
}

/// Puts what is in the file in the place of what is in the album. When it cannot be opened, the album stays as it was.
pub fn open(files: &mut dyn Files, file: &str, album: &mut Album, rule: Rule) -> Result<Opened, Fault> {
    let found = find(files, file, album.free(), rule)?;
    album.take(found.size, found.count, found.rate);
    album.go_to(found.open);
    Ok(found.opened)
}

fn find(files: &mut dyn Files, file: &str, free: &mut [u8], rule: Rule) -> Result<Found, Fault> {
    if let Some((folder, name)) = file.rsplit_once('/').filter(|_| !file.starts_with('/'))
        && let Some(rate) = read_speed(files, folder)?
        && let Some(stem) = stem_of(files, folder, name)?
    {
        return read_folder(files, folder, stem.as_str(), name, rate, free, rule);
    }
    let mut source = Source::new(files, file);
    let mut head = [0; 8];
    let count = head.iter_mut().zip(&mut source).map(|(place, byte)| *place = byte).count();
    let found = if head == SIGNATURE {
        read_png(&mut source, free, rule)
    } else if count > 0 && head[..count].iter().all(|byte| matches!(byte, b' '..=b'~' | b'\t' | b'\r' | b'\n')) {
        source.restart();
        read_code(&mut source, free)
    } else {
        read_bmx(head, &mut source, free)
    };
    // What the card did comes before what is missing for it.
    let mut found = source.trouble.map_or(found, |trouble| Err(Fault::from(trouble)))?;
    found.opened.is_ours = file.ends_with(found.opened.format.ending());
    Ok(found)
}

fn single(format: Format, size: Size, is_whole: bool) -> Found {
    let opened = Opened { format, is_folder: false, is_whole, is_ours: false };
    Found { opened, size, count: 1, open: 0, rate: FIRST_RATE }
}

/// Whether there is room for these frames, and for the one that the album needs beside them.
fn check_room(size: Size, count: usize, free: &[u8]) -> Result<(), Fault> {
    if count >= usize::from(u16::MAX) || !size.fits(count) {
        return Err(Fault::TooLarge);
    }
    if (count + 1) * size.bytes() <= free.len() { Ok(()) } else { Err(Fault::NoRoom) }
}

/// After the signature.
fn read_png(source: &mut Source<'_>, free: &mut [u8], rule: Rule) -> Result<Found, Fault> {
    let (size, is_whole) = png::read(source, free, rule)?;
    check_room(size, 1, free)?;
    Ok(single(Format::Png, size, is_whole))
}

/// The size, which is the start of the file, and then an icon.
fn read_bmx(head: [u8; 8], source: &mut Source<'_>, free: &mut [u8]) -> Result<Found, Fault> {
    let [a, b, c, d, rest @ ..] = head;
    let sides = [[a, b, c, d], rest].map(|side| u16::try_from(u32::from_le_bytes(side)));
    let [Ok(width), Ok(height)] = sides else { return Err(Fault::OtherKind) };
    let size = checked(width, height)?;
    check_room(size, 1, free)?;
    let mut source = source.peekable();
    if source.peek().is_none() {
        return Err(Fault::Damaged);
    }
    let rows = &mut free[..size.bytes()];
    rows.fill(0);
    let is_whole = expand(&mut source, rows) == Some(rows.len());
    trim(size, rows);
    Ok(single(Format::Bmx, size, is_whole))
}

fn checked(width: u16, height: u16) -> Result<Size, Fault> {
    match (width, height) {
        (0, _) | (_, 0) => Err(Fault::Damaged),
        _ if width.max(height) > LONGEST_SIDE => Err(Fault::TooLarge),
        _ => Ok(Size { width, height }),
    }
}

/// C code with one icon, or an XBM, which is C code too.
fn read_code(source: &mut Source<'_>, free: &mut [u8]) -> Result<Found, Fault> {
    let facts = Facts::read(source)?;
    let size = checked(facts.width.ok_or(Fault::OtherKind)?, facts.height.ok_or(Fault::OtherKind)?)?;
    if facts.lists == 0 {
        return Err(Fault::Damaged);
    }
    check_room(size, facts.lists.into(), free)?;

    source.restart();
    let mut tokens = Tokens(source.peekable());
    let mut is_whole = facts.count.is_none_or(|count| count == facts.lists);
    for frame in free.chunks_exact_mut(size.bytes()).take(facts.lists.into()) {
        frame.fill(0);
        let mut list = List { first: tokens.next_list(), tokens: &mut tokens };
        is_whole &= if facts.is_icon {
            expand(&mut list, frame) == Some(frame.len())
        } else {
            frame.iter_mut().all(|row| list.next().map(|byte| *row = byte).is_some())
        };
        // What more there is in it is not of the next one.
        list.for_each(drop);
    }
    trim(size, &mut free[..usize::from(facts.lists) * size.bytes()]);
    let rate = facts.rate.filter(|rate| *rate > 0).map_or(FIRST_RATE, speed);
    let format = if facts.is_icon { Format::C } else { Format::Xbm };
    Ok(Found { count: facts.lists, rate, ..single(format, size, is_whole) })
}

fn speed(rate: u16) -> u8 {
    rate.clamp((*RATES.start()).into(), (*RATES.end()).into()) as u8
}

/// What the code says, before any picture is read.
#[derive(Default)]
struct Facts {
    width: Option<u16>,
    height: Option<u16>,
    count: Option<u16>,
    rate: Option<u16>,
    /// Lists of numbers, each of them a frame.
    lists: u16,
    /// The size is a part of an icon of the firmware, whose frames are packed. In an XBM it is defined by itself.
    is_icon: bool,
}

impl Facts {
    fn read(source: &mut Source<'_>) -> Result<Self, Fault> {
        let mut tokens = Tokens(source.peekable());
        let mut facts = Self::default();
        // The name that waits for its number, and whether there was a = between them.
        let (mut name, mut is_given) = (None, false);
        while let Some(token) = tokens.next() {
            match token {
                Token::Name(ending) => (name, is_given) = (Some(ending), false),
                Token::Mark(b'=') => is_given = true,
                Token::Mark(b'{') if tokens.has_number_next() => {
                    facts.lists = facts.lists.saturating_add(1);
                    name = None;
                }
                Token::Mark(_) => name = None,
                Token::Number(number) => {
                    let Some(name) = name.take() else { continue };
                    let is = |field: &[u8]| {
                        let before = name.len() - field.len() - 1;
                        name.ends_with(field) && matches!(name[before], 0 | b'_')
                    };
                    let place = if is(b"width") {
                        facts.is_icon = is_given;
                        &mut facts.width
                    } else if is(b"height") {
                        &mut facts.height
                    } else if is(b"frame_count") {
                        &mut facts.count
                    } else if is(b"frame_rate") {
                        &mut facts.rate
                    } else {
                        continue;
                    };
                    // With two pictures in it, nobody could say which one was meant.
                    if place.replace(number.try_into().unwrap_or(u16::MAX)).is_some() {
                        return Err(Fault::OtherKind);
                    }
                }
            }
        }
        Ok(facts)
    }
}

/// Enough for the last letters of a name to say what it is, and for the one before them.
type Ending = [u8; 12];

enum Token {
    Name(Ending),
    Number(u32),
    Mark(u8),
}

/// The words, numbers and marks of C code, without what is only for who reads it.
struct Tokens<I: Iterator<Item = u8>>(Peekable<I>);

impl<I: Iterator<Item = u8>> Tokens<I> {
    /// Goes past the start of the next list of numbers, and gives its first one.
    fn next_list(&mut self) -> Option<u32> {
        let mut is_open = false;
        self.find_map(|token| match token {
            Token::Number(number) if is_open => Some(number),
            token => {
                is_open = matches!(token, Token::Mark(b'{'));
                None
            }
        })
    }

    fn has_number_next(&mut self) -> bool {
        while self.0.next_if(u8::is_ascii_whitespace).is_some() {}
        self.0.peek().is_some_and(u8::is_ascii_digit)
    }

    fn skip_comment(&mut self, is_line: bool) {
        let mut before = 0;
        self.0.find(|byte| {
            let is_end = if is_line { *byte == b'\n' } else { [before, *byte] == *b"*/" };
            before = *byte;
            is_end
        });
    }

    fn word(&mut self, first: u8) -> Token {
        let mut ending = [0; 12];
        // As in C: 10, or 0x0a.
        let (mut number, mut base) = (0_u32, 10);
        let mut next = Some(first);
        while let Some(byte) = next {
            ending.rotate_left(1);
            ending[11] = byte;
            if matches!(byte, b'x' | b'X') {
                base = 16;
            } else if let Some(digit) = char::from(byte).to_digit(base) {
                number = number.saturating_mul(base).saturating_add(digit);
            }
            next = self.0.next_if(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
        }
        if first.is_ascii_digit() { Token::Number(number) } else { Token::Name(ending) }
    }
}

impl<I: Iterator<Item = u8>> Iterator for Tokens<I> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        loop {
            let byte = self.0.next()?;
            match byte {
                b'/' if self.0.next_if_eq(&b'/').is_some() => self.skip_comment(true),
                b'/' if self.0.next_if_eq(&b'*').is_some() => self.skip_comment(false),
                _ if byte.is_ascii_whitespace() => {}
                _ if byte.is_ascii_alphanumeric() || byte == b'_' => return Some(self.word(byte)),
                _ => return Some(Token::Mark(byte)),
            }
        }
    }
}

/// The bytes of a list, up to its end.
struct List<'a, I: Iterator<Item = u8>> {
    first: Option<u32>,
    tokens: &'a mut Tokens<I>,
}

impl<I: Iterator<Item = u8>> Iterator for List<'_, I> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        let number = self.first.take()?;
        let next = self.tokens.find_map(|token| match token {
            Token::Mark(b',') => None,
            Token::Number(number) => Some(Some(number)),
            Token::Mark(_) | Token::Name(_) => Some(None),
        });
        self.first = next.flatten();
        // It is no picture of ours when a number does not fit, and then the frame ends here.
        u8::try_from(number).ok()
    }
}

/// How fast the frames in this folder go. None is that it is not an animation.
fn read_speed(files: &mut dyn Files, folder: &str) -> Result<Option<u8>, Fault> {
    let mut text = [0; 16];
    let count = match files.read(file_named(folder, SPEED, None)?.as_str(), 0, &mut text) {
        Err(Trouble::Gone) => return Ok(None),
        count => count?,
    };
    // The program that came with Momentum's IconEdit puts each digit on a line of its own.
    let digits = text[..count].iter().filter(|byte| byte.is_ascii_digit());
    let rate = digits.fold(0_u16, |rate, digit| rate.saturating_mul(10).saturating_add((digit - b'0').into()));
    Ok(Some(if rate == 0 { FIRST_RATE } else { speed(rate) }))
}

/// The number at the end of the name of a PNG, and what is before it.
fn numbered(name: &str) -> Option<(&str, u32)> {
    let (name, end) = name.split_at_checked(name.len().checked_sub(4)?)?;
    let stem = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
    let number = cut(name, stem.len()..).parse().ok()?;
    end.eq_ignore_ascii_case(Format::Png.ending()).then_some((stem, number))
}

/// What comes before the number in the name of each frame. Of the speed, it is that of the first PNG beside it.
fn stem_of(files: &mut dyn Files, folder: &str, name: &str) -> Result<Option<Line>, Fault> {
    let line = |(stem, _): (&str, u32)| Line::from_format(format_args!("{stem}"));
    let mut stem = numbered(name).map(line);
    if SPEED.strip_prefix('/') == Some(name) {
        files.list(folder, &mut |entry| {
            stem = numbered(entry.name).map(line);
            stem.is_none()
        })?;
    }
    Ok(stem)
}

fn read_folder(
    files: &mut dyn Files,
    folder: &str,
    stem: &str,
    chosen: &str,
    rate: u8,
    free: &mut [u8],
    rule: Rule,
) -> Result<Found, Fault> {
    let mut size = None;
    let (mut count, mut open, mut is_whole) = (0_u16, 0, true);
    let mut last = None;
    loop {
        let mut next: Option<(u32, Line)> = None;
        files.list(folder, &mut |entry| {
            if let Some((own, number)) = numbered(entry.name).filter(|_| !entry.is_folder)
                && own == stem
                && last.is_none_or(|last| number > last)
                && next.as_ref().is_none_or(|(next, _)| number < *next)
            {
                next = Some((number, Line::from_format(format_args!("{}", entry.name))));
            }
            true
        })?;
        let Some((number, name)) = next else { break };
        last = Some(number);
        if name.as_str() == chosen {
            open = count;
        }
        let file = Line::from_format(format_args!("{folder}/{}", name.as_str()));
        let mut source = Source::new(files, file.as_str());
        let used = usize::from(count) * size.map_or(0, Size::bytes);
        let found = if (&mut source).take(SIGNATURE.len()).eq(SIGNATURE) {
            png::read(&mut source, &mut free[used..], rule)
        } else {
            Err(Fault::Damaged)
        };
        let (own, is_this_whole) = source.trouble.map_or(found, |trouble| Err(trouble.into()))?;
        if *size.get_or_insert(own) != own {
            return Err(Fault::Damaged);
        }
        count += 1;
        is_whole &= is_this_whole;
        check_room(own, count.into(), free)?;
    }
    let size = size.ok_or(Fault::Damaged)?;
    let name = folder.rsplit('/').next().unwrap_or(folder);
    let is_ours = stem == Line::from_format(format_args!("A_{name}_")).as_str();
    Ok(Found { opened: Opened { format: Format::Png, is_folder: true, is_whole, is_ours }, size, count, open, rate })
}

/// A file, byte by byte.
pub struct Source<'a> {
    pub(crate) files: &'a mut dyn Files,
    name: &'a str,
    /// Where the next piece starts.
    from: u32,
    piece: [u8; 128],
    next: usize,
    end: usize,
    /// Why it ended before its end.
    trouble: Option<Trouble>,
}

impl<'a> Source<'a> {
    fn new(files: &'a mut dyn Files, name: &'a str) -> Self {
        Self { files, name, from: 0, piece: [0; 128], next: 0, end: 0, trouble: None }
    }

    fn restart(&mut self) {
        (self.from, self.next, self.end) = (0, 0, 0);
    }
}

impl Iterator for Source<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.next == self.end {
            if self.trouble.is_some() {
                return None;
            }
            match self.files.read(self.name, self.from, &mut self.piece) {
                Ok(count) => {
                    (self.next, self.end) = (0, count);
                    self.from += count as u32;
                }
                Err(trouble) => self.trouble = Some(trouble),
            }
            if self.next == self.end {
                return None;
            }
        }
        self.next += 1;
        Some(self.piece[self.next - 1])
    }
}
