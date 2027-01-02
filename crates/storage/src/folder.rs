// SPDX-License-Identifier: GPL-3.0-only

//! Finding a file in its folder, and changing what the folder has: a few entries of 32 bytes in a row for each file, with
//! the name, the size and the place.

use crate::{
    Error, Stamp, Volume,
    blocks::{BLOCK, Blocks},
    names::{PLAN, from_code_page, same, to_code_page, upper},
    numbers::{long, put_long, put_wide, put_word, wide, word},
    table::{ALL, BEFORE, CASES as LETTER_TABLE, FILE as IT, FOLDER as OPEN, LOOSE, NODES, Node, PIECE, ROOT},
};

pub(crate) const ENTRY: usize = 32;
pub(crate) type Raw = [u8; ENTRY];
/// The entries that the volume has: the first two of a file, and one that is being changed.
pub(crate) const HEAD: usize = 0;
pub(crate) const STREAM: usize = 1;
pub(crate) const OTHER: usize = 2;
/// So many entries of 8 words fit in the plan, beside what else a change has.
const IN_PLAN: u8 = 4;
const PER_BLOCK: u32 = (BLOCK / ENTRY) as u32;

pub(crate) const READ_ONLY: u8 = 0x01;
pub(crate) const HIDDEN: u8 = 0x02;
pub(crate) const SYSTEM: u8 = 0x04;
const LABEL: u8 = 0x08;
pub(crate) const FOLDER: u8 = 0x10;
pub(crate) const ARCHIVE: u8 = 0x20;
/// How FAT marks an entry that only has letters of a long name.
const LONG_NAME: u8 = 0x0f;
/// The first byte of an entry of FAT that is no longer in use.
const ERASED: u8 = 0xe5;
pub(crate) const BITMAP: u8 = 0x81;
pub(crate) const CASES: u8 = 0x82;
const CARD_LABEL: u8 = 0x83;
const FILE: u8 = 0x85;
const STREAM_MARK: u8 = 0xc0;
const LETTERS: u8 = 0xc1;

/// Where the letters of a long name are in an entry of FAT. One of exFAT has 15, from its third byte on.
const PLACES: [u8; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

/// Entries in a row in a folder. The longest set has 21 of them, which touches three blocks at most.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Span {
    blocks: [u32; 3],
    /// Which entry of the first block is the first.
    at: u8,
    pub count: u8,
}

impl Span {
    pub const NONE: Self = Self { blocks: [0; 3], at: 0, count: 0 };

    fn push(&mut self, block: u32, at: u32) {
        if self.count == 0 {
            *self = Self { blocks: [block, 0, 0], at: at as u8, count: 0 };
        }
        if let Some(last) = self.blocks.get_mut(usize::from((self.at + self.count) / 16)) {
            *last = block;
        }
        self.count += 1;
    }

    /// The block of an entry, and its number there.
    pub fn place(&self, number: u8) -> (u32, usize) {
        let at = usize::from(self.at + number);
        (self.blocks.get(at / 16).copied().unwrap_or(0), at % 16)
    }
}

/// The short name that every file on FAT has: eight letters and three.
#[derive(Clone, Copy)]
pub(crate) struct Short {
    letters: [u8; 11],
    /// Which of the two parts is in small letters.
    small: u8,
    /// It says everything, so that no long name is needed.
    is_whole: bool,
    /// The sum of the long name, which gives it letters when the first numbers are taken.
    seed: u16,
}

/// A bit for each letter that no name can have: those below the space, `"*/:<>?\\|` and the one that deletes.
const BAD: [u32; 4] = [u32::MAX, 0xd400_8404, 0x1000_0000, 0x9000_0000];

const SMALL_NAME: u8 = 0x08;
const SMALL_ENDING: u8 = 0x10;
/// How many numbers a short name tries before it takes letters from a sum of the long one, and how many it tries in one
/// look through the folder.
const NUMBERED: u32 = 4;
const TRIED: u32 = 32;

impl Short {
    pub const NONE: Self = Self { letters: [0; 11], small: 0, is_whole: false, seed: 0 };

    fn new(name: &[u16]) -> Self {
        let mut short = Self { letters: [b' '; 11], small: 0, is_whole: true, seed: 0 };
        // A name that starts with a dot has no ending.
        let dot = name.iter().rposition(|&letter| letter == u16::from(b'.')).filter(|&at| at > 0);
        let (mut at, mut end, mut flag, mut large) = (0, 8, SMALL_NAME, 0);
        for (number, &letter) in name.iter().enumerate() {
            short.seed = short.seed.rotate_right(1).wrapping_add(letter);
            if Some(number) == dot {
                (at, end, flag) = (8, 11, SMALL_ENDING);
                continue;
            }
            // The second half of a letter that takes two.
            if matches!(letter, 0xdc00..0xe000) {
                continue;
            }
            let letter = u8::try_from(letter).unwrap_or(0);
            let fits = letter.is_ascii_alphanumeric()
                || matches!(letter, b'!' | b'#'..=b')' | b'-' | b'@' | b'^'..=b'`' | b'{' | b'}' | b'~');
            short.is_whole &= fits && at < end;
            if matches!(letter, b'.' | b' ') || at >= end {
                continue;
            }
            if letter.is_ascii_uppercase() {
                large |= flag;
            }
            if letter.is_ascii_lowercase() {
                short.small |= flag;
            }
            short.letters[at] = if fits { letter.to_ascii_uppercase() } else { b'_' };
            at += 1;
        }
        short.is_whole &= large & short.small == 0 && short.letters[0] != b' ';
        if !short.is_whole {
            short.small = 0;
        }
        short
    }

    /// The short name with a number, for when it does not say everything: `REMOTE~1`, and `RE4F2A~1` once those
    /// with the lower numbers are taken.
    fn numbered(&self, number: u32) -> [u8; 11] {
        let mut letters = self.letters;
        let stem = letters[..8].iter().position(|&letter| letter == b' ').unwrap_or(8);
        let (mut at, mut digit) = (stem.min(6), b'1' + number as u8);
        if number >= NUMBERED {
            let mixed = self.seed.wrapping_add((number as u16).wrapping_mul(0x9e37));
            (at, digit) = (stem.min(2), b'1');
            for place in 0..4 {
                letters[at] = b"0123456789ABCDEF"[usize::from(mixed >> (12 - 4 * place) & 0xf)];
                at += 1;
            }
        }
        letters[at..8].fill(b' ');
        (letters[at], letters[at + 1]) = (b'~', digit);
        letters
    }
}

/// The sum that ties the entries of a long name to the short one.
fn short_sum(entry: &Raw) -> u8 {
    entry[..11].iter().fold(0, |sum: u8, &letter| sum.rotate_right(1).wrapping_add(letter))
}

/// Adds an entry to the sum of a set of exFAT. The sum itself, in the first entry, is left out.
fn set_sum(mut sum: u16, entry: &Raw, is_first: bool) -> u16 {
    for (at, &byte) in entry.iter().enumerate() {
        if !is_first || at / 2 != 1 {
            sum = sum.rotate_right(1).wrapping_add(byte.into());
        }
    }
    sum
}

/// The name that the short form alone makes. Gives how many letters it has.
fn short_letters(head: &Raw, into: &mut [u16]) -> usize {
    let mut length = 0;
    let mut spaces = 0;
    for (at, &letter) in head[..11].iter().enumerate() {
        if at == 8 {
            spaces = 0;
        }
        if letter == b' ' {
            spaces += 1;
            continue;
        }
        if at >= 8 && at - spaces == 8 {
            into[length] = u16::from(b'.');
            length += 1;
        }
        // A space that is not at the end is a letter like the others.
        for _ in 0..core::mem::take(&mut spaces) {
            into[length] = u16::from(b' ');
            length += 1;
        }
        // The mark of an erased entry is a letter in some code pages, and this is how it is kept.
        let letter = if at == 0 && letter == 0x05 { ERASED } else { letter };
        let small = if at < 8 { SMALL_NAME } else { SMALL_ENDING };
        let letter = if head[12] & small != 0 { letter.to_ascii_lowercase() } else { letter };
        into[length] = from_code_page(letter);
        length += 1;
    }
    length
}

/// The entry of the root that has the name of the card. It has 11 letters at most.
pub(crate) fn label_entry(is_exfat: bool, label: &str) -> Result<Raw, Error> {
    let mut entry = [0; ENTRY];
    if is_exfat {
        entry[0] = CARD_LABEL;
    } else {
        entry[..12].copy_from_slice(b"           \x08");
    }
    let mut count = 0;
    for letter in label.encode_utf16() {
        if count == 11 || letter < 0x20 {
            return Err(Error::BadName);
        }
        if is_exfat {
            put_word(&mut entry, 2 + 2 * count, letter.into());
        } else {
            let byte = to_code_page(upper(letter));
            if matches!(byte, 0 | b'"' | b'*'..=b',' | b'.' | b'/' | b':'..=b'?' | b'['..=b']' | b'|') {
                return Err(Error::BadName);
            }
            entry[count] = byte;
        }
        count += 1;
    }
    if is_exfat {
        entry[1] = count as u8;
    } else if entry[0] == ERASED {
        entry[0] = 0x05;
    }
    Ok(entry)
}

impl<B: Blocks> Volume<B> {
    pub(crate) fn entry(&mut self, (block, at): (u32, usize)) -> Option<&mut Raw> {
        Some(&mut self.load(block)?.as_chunks_mut().0[at % 16])
    }

    pub(crate) fn attributes(&self) -> u8 {
        if self.is_exfat() { self.s.e[HEAD][4] } else { self.s.e[HEAD][11] }
    }

    pub(crate) fn is_folder(&self) -> bool {
        self.attributes() & FOLDER != 0
    }

    /// The size of the file that was found, and how much of it was ever written. The rest reads as zeros.
    pub(crate) fn sizes(&self) -> (u64, u64) {
        if !self.is_exfat() {
            let size = long(&self.s.e[HEAD], 28).into();
            return (size, size);
        }
        let size = wide(&self.s.e[STREAM], 24);
        (size, size.min(wide(&self.s.e[STREAM], 8)))
    }

    /// The first cluster of the file that was found.
    fn first(&self) -> u32 {
        if self.is_exfat() {
            long(&self.s.e[STREAM], 20)
        } else {
            word(&self.s.e[HEAD], 26) | (word(&self.s.e[HEAD], 20) & 0x0fff) << 16
        }
    }

    /// Makes the file that was found one of the nodes. The card says where it is, and it can say anything, so this is where
    /// it is checked. The node is empty if that makes no sense.
    pub(crate) fn take_up(&mut self, node: usize) -> Option<()> {
        let (size, valid) = self.sizes();
        let is_exfat = self.is_exfat();
        let mut it = Node { first: self.first(), count: ALL, span: self.s.span, size, valid, ..Node::NONE };
        let is_empty = if is_exfat { size == 0 } else { it.first == 0 };
        let mut is_whole = self.has(it.first) && !is_empty;
        if is_exfat {
            it.solid = self.s.e[STREAM][1] & 2 != 0;
            let most = if it.solid { (self.s.clusters + 2).wrapping_sub(it.first) } else { self.s.clusters };
            is_whole &= size <= self.bytes_of(most);
            it.count = if is_whole { self.clusters_for(size) } else { 0 };
        }
        if !is_whole {
            (it.first, it.count, it.solid) = (0, 0, false);
        }
        self.s.n[node % NODES] = it;
        if is_whole || is_empty { Some(()) } else { self.no(Error::Corrupt) }
    }

    /// Goes into the folder that was found.
    pub(crate) fn go_in(&mut self) -> Option<()> {
        self.take_up(OPEN)?;
        // On FAT it has a cluster from the start, with the way back in it.
        if self.s.n[OPEN].first == 0 && !self.is_exfat() {
            return self.no(Error::Corrupt);
        }
        self.start(0);
        Some(())
    }

    /// How a folder of FAT calls the one that is open: by its first cluster, and the root is always 0.
    pub(crate) fn above(&self) -> u32 {
        if self.s.n[OPEN].span.count > 0 { self.s.n[OPEN].first } else { 0 }
    }

    /// Goes to the folder that a path is in. The last name of the path is then the one that is wanted, and it has no
    /// letters when the path is that of the root.
    pub(crate) fn enter(&mut self, path: &str) -> Option<()> {
        self.go_along(path, true)
    }

    /// The same, when something is going to have that name.
    pub(crate) fn enter_new(&mut self, path: &str, root: Error) -> Option<()> {
        self.check_new(path, root)?;
        self.enter(path)
    }

    /// Whether a file can have the last name of a path, which is said before anything about the folders. `root` is the
    /// error for the path of the root.
    fn check_new(&mut self, path: &str, root: Error) -> Option<()> {
        self.check_root(path, root)?;
        self.check_name()
    }

    fn check_root(&mut self, path: &str, root: Error) -> Option<()> {
        self.go_along(path, false)?;
        if self.s.wanted_length == 0 { self.no(root) } else { Some(()) }
    }

    /// Takes one name of a path after the other, and goes into the folder of each but the last, or only past it.
    fn go_along(&mut self, path: &str, goes_in: bool) -> Option<()> {
        self.s.n[OPEN] = self.s.n[ROOT];
        (self.s.is_wanted, self.s.wanted_length) = (true, 0);
        let mut is_over = false;
        for letter in path.encode_utf16() {
            if letter == u16::from(b'/') {
                is_over = true;
                continue;
            }
            if core::mem::take(&mut is_over) {
                if goes_in {
                    self.enter_wanted()?;
                }
                self.s.wanted_length = 0;
            }
            if let Some(place) = self.name.get_mut(self.s.wanted_length) {
                *place = letter;
            }
            self.s.wanted_length += 1;
        }
        Some(())
    }

    fn enter_wanted(&mut self) -> Option<()> {
        if self.s.wanted_length == 0 {
            return Some(());
        }
        if !self.find()? {
            return self.no(Error::NotFound);
        }
        if !self.is_folder() {
            return self.no(Error::NotAFolder);
        }
        if self.s.span == self.s.barred {
            return self.no(Error::Inside);
        }
        self.go_in()
    }

    /// Goes to the folder that a path leads to.
    pub(crate) fn enter_folder(&mut self, path: &str) -> Option<()> {
        self.enter(path)?;
        self.enter_wanted()
    }

    /// Goes to the file or folder that a path leads to. The root is an error, which is the one that is given.
    pub(crate) fn find_path(&mut self, path: &str, root: Error) -> Option<()> {
        self.check_root(path, root)?;
        self.enter(path)?;
        if self.find()? { Some(()) } else { self.no(Error::NotFound) }
    }

    /// Whether somebody else holds the file that was found.
    pub(crate) fn check_free(&mut self) -> Option<()> {
        if self.s.held_span == self.s.span { self.no(Error::InUse) } else { Some(()) }
    }

    pub(crate) fn find(&mut self) -> Option<bool> {
        self.start(0);
        self.look()
    }

    fn look(&mut self) -> Option<bool> {
        while self.next()? {
            let wanted = self.name.get(..self.s.wanted_length).unwrap_or_default();
            if self.s.is_same && self.s.letters_found == wanted.len() {
                return Some(true);
            }
            // A file of FAT also answers to its short name, for every system that reads the card.
            let mut short = [0; 24];
            if !self.is_exfat() {
                let length = short_letters(&self.s.e[HEAD], &mut short);
                if same(&short[..length], wanted) {
                    return Some(true);
                }
            }
        }
        Some(false)
    }

    /// Starts to go through the folder, at the entry with this number.
    pub(crate) fn start(&mut self, index: u32) {
        (self.s.index, self.s.here) = (index, 0);
    }

    /// The block of the entry that comes next, or 0 at the end of the folder.
    fn here(&mut self) -> Option<u32> {
        // The most entries that a folder of FAT has. The one of exFAT is larger than any card needs.
        let most = if self.is_exfat() { 8_388_608 } else { 65_536 };
        if self.s.index >= most {
            return Some(0);
        }
        if self.s.here == 0 || self.s.index.is_multiple_of(PER_BLOCK) {
            self.s.here = self.block(OPEN, self.s.index / PER_BLOCK, false)?;
        }
        Some(self.s.here)
    }

    /// Goes on to the next file or folder. Its entries and its name are in the volume.
    pub(crate) fn next(&mut self) -> Option<bool> {
        let is_exfat = self.is_exfat();
        let is_root = self.s.n[OPEN].span.count == 0;
        // How many entries of the file are still to come, which only exFAT says.
        let mut left = 0;
        self.s.span = Span::NONE;
        loop {
            let index = self.s.index;
            let block = self.here()?;
            if block == 0 {
                return Some(false);
            }
            let at = index % PER_BLOCK;
            let entry = *self.entry((block, at as usize))?;
            self.s.index += 1;
            let kind = entry[0];
            let is_free = if is_exfat { kind & 0x80 == 0 } else { matches!(kind, 0 | ERASED) };
            if self.s.room.count < self.s.needed {
                if is_free {
                    self.s.room.push(block, at);
                } else {
                    self.s.room.count = 0;
                }
            }
            if kind == 0 {
                // Nothing in use comes after this one.
                return Some(false);
            }
            let is_long = !is_exfat && entry[11] & 0x3f == LONG_NAME;
            // What is free, the first of a file, or the first part of a long name.
            if is_free || is_exfat && kind == FILE || is_long && kind & 0x40 != 0 || self.s.span.count > 20 {
                (self.s.span, left) = (Span::NONE, 0);
            }
            if is_free {
                continue;
            }
            let is_label = if is_exfat { kind == CARD_LABEL } else { !is_long && entry[11] & LABEL != 0 };
            if is_label {
                if is_root {
                    self.s.label = Span::NONE;
                    self.s.label.push(block, at);
                }
                self.s.span = Span::NONE;
                continue;
            }
            if is_exfat {
                if is_root && matches!(kind, BITMAP | CASES) {
                    self.note_table(&entry)?;
                }
                if kind == FILE && (2..=18).contains(&entry[1]) {
                    left = entry[1] + 1;
                }
                if left == 0 {
                    continue;
                }
                left -= 1;
            } else if !is_long {
                if self.s.needed > 0 && kind == self.s.short.letters[0] {
                    for number in 0..TRIED {
                        if self.s.short.numbered(self.s.tried + number) == entry[..11] {
                            self.s.taken_names |= 1 << number;
                        }
                    }
                }
                // The two that lead back.
                if kind == b'.' {
                    self.s.span = Span::NONE;
                    continue;
                }
            }
            if self.s.span.count == 0 {
                self.s.first_index = index;
            }
            self.s.span.push(block, at);
            if left > 0 || is_long {
                continue;
            }
            let mut is_whole = self.read_set()?;
            if !is_whole && !is_exfat {
                // The long name is of a file that is gone, and this one has its short name.
                (self.s.first_index, self.s.span) = (index, Span::NONE);
                self.s.span.push(block, at);
                is_whole = self.read_set()?;
            }
            // The hidden file is ours, and nobody is to see it, much less to delete it.
            let is_ours =
                self.s.note != 0 && is_root && self.has(self.first()) && self.block_of(self.first()) == self.s.note;
            if is_whole && !is_ours {
                return Some(true);
            }
            self.s.span = Span::NONE;
        }
    }

    /// Reads the entries of a file, which are those of `span`, and its name: into the volume, or only to compare it with the
    /// one that is wanted. Gives whether they belong together.
    pub(crate) fn read_set(&mut self) -> Option<bool> {
        let (span, is_exfat) = (self.s.span, self.is_exfat());
        let last = span.count.wrapping_sub(1);
        self.s.e[HEAD] = *self.entry(span.place(if is_exfat { 0 } else { last }))?;
        let (mut sum, mut letters, mut is_whole) = (0, 0, true);
        self.s.is_same = true;
        for number in 0..span.count {
            let entry = *self.entry(span.place(number))?;
            if is_exfat {
                sum = set_sum(sum, &entry, number == 0);
                if number == 1 {
                    self.s.e[STREAM] = entry;
                }
                // The stream comes first, and then the name. Others may come after those.
                let (from, most) = (usize::from(number.wrapping_sub(2)) * 15, self.s.e[STREAM][3].into());
                let kind = match number {
                    0 => FILE,
                    1 => STREAM_MARK,
                    _ if from < most => LETTERS,
                    _ => entry[0] | 0xc0,
                };
                is_whole &= entry[0] == kind;
                if kind == LETTERS {
                    letters = self.read_letters(&entry, from, most);
                }
                if number == last {
                    is_whole &= u32::from(sum) == word(&self.s.e[HEAD], 2) && letters > 0 && letters == most;
                }
            } else if number < last {
                // The last part comes first.
                let part = last - number;
                is_whole &= entry[0] & 0x3f == part && entry[13] == short_sum(&self.s.e[HEAD]);
                letters = letters.max(self.read_letters(&entry, usize::from(part - 1) * 13, 255));
            } else if letters == 0 {
                let mut short = [0; 24];
                letters = short_letters(&entry, &mut short);
                for (at, &letter) in short[..letters].iter().enumerate() {
                    self.read_letter(at, letter);
                }
            }
        }
        self.s.letters_found = letters;
        Some(is_whole)
    }

    /// A sum of what the file that was found has for as long as it keeps its name: the name itself, and when it was made.
    pub(crate) fn mark(&mut self) -> Option<u32> {
        let (span, is_exfat) = (self.s.span, self.is_exfat());
        let mut sum = oxiflipper_hash::Crc32::new();
        for number in 0..span.count {
            let entry = self.entry(span.place(number))?;
            if if is_exfat { number > 1 } else { number + 1 < span.count } {
                sum.add(entry);
            }
        }
        let head = &self.s.e[HEAD];
        if is_exfat {
            sum.add(&head[8..12]);
        } else {
            sum.add(&head[..11]);
            sum.add(&head[12..18]);
        }
        Some(sum.sum())
    }

    /// Where a letter of a name is in an entry.
    fn letter_at(&self, number: usize) -> usize {
        if self.is_exfat() { 2 + 2 * number } else { PLACES[number % 13].into() }
    }

    fn per_entry(&self) -> usize {
        if self.is_exfat() { 15 } else { 13 }
    }

    /// Takes the letters of an entry into the name, from a place on. Gives where the name ends by now.
    fn read_letters(&mut self, entry: &Raw, from: usize, most: usize) -> usize {
        for number in 0..self.per_entry() {
            let letter = word(entry, self.letter_at(number) % 31) as u16;
            let at = from + number;
            if at >= most || !self.is_exfat() && matches!(letter, 0 | 0xffff) {
                return at;
            }
            self.read_letter(at, letter);
        }
        from + self.per_entry()
    }

    fn read_letter(&mut self, at: usize, letter: u16) {
        let place = &mut self.name[at % 256];
        if self.s.is_wanted {
            self.s.is_same &= upper(*place) == upper(letter);
        } else {
            *place = letter;
        }
    }

    /// Whether a file may get the name that is wanted.
    pub(crate) fn check_name(&mut self) -> Option<()> {
        let name = self.name.get(..self.s.wanted_length.min(256)).unwrap_or_default();
        let is_bad = |&letter: &u16| letter < 128 && BAD[usize::from(letter / 32)] >> (letter % 32) & 1 != 0;
        // A computer with Windows cannot open a name that ends like this. It also covers "." and "..".
        let ends_badly = name.last().is_none_or(|&last| last == u16::from(b'.') || last == u16::from(b' '));
        let is_plan = name.len() == PLAN.len()
            && name.iter().zip(PLAN.bytes()).all(|(&letter, known)| upper(letter) == known.into());
        if ends_badly || name.len() > 255 || name.iter().any(is_bad) || is_plan {
            return self.no(Error::BadName);
        }
        Some(())
    }

    /// Free entries for the name that is wanted, for which the folder may grow, and the short name to give it. If something
    /// has the name already, it is found and this gives `true`.
    pub(crate) fn make_room(&mut self) -> Option<bool> {
        let length = self.s.wanted_length.min(255);
        self.s.short = Short::new(&self.name[..length]);
        let is_exfat = self.is_exfat();
        let is_one = self.s.short.is_whole && !is_exfat;
        let parts = if is_one { 0 } else { length.div_ceil(self.per_entry()) };
        self.s.tried = 0;
        loop {
            (self.s.room, self.s.taken_names) = (Span::NONE, 0);
            self.s.needed = 1 + u8::from(is_exfat) + parts as u8;
            self.start(0);
            while self.look()? {
                if self.s.span != self.s.barred {
                    self.s.needed = 0;
                    return Some(true);
                }
            }
            if is_exfat || is_one {
                break;
            }
            let number = (!self.s.taken_names).trailing_zeros();
            if number < TRIED {
                self.s.short.letters = self.s.short.numbered(self.s.tried + number);
                break;
            }
            self.s.tried += TRIED;
        }
        self.fill_room()?;
        Some(false)
    }

    /// Goes on past the last entry in use until there is room, and makes the folder larger for that.
    pub(crate) fn fill_room(&mut self) -> Option<()> {
        while self.s.room.count < self.s.needed {
            let block = self.here()?;
            if block == 0 {
                self.grow()?;
                continue;
            }
            self.s.room.push(block, self.s.index % PER_BLOCK);
            self.s.index += 1;
        }
        self.s.needed = 0;
        Some(())
    }

    /// One more cluster of free entries. This is a change of its own: a folder with more room looks the same.
    fn grow(&mut self) -> Option<()> {
        let first = self.s.n[OPEN].first;
        if first == 1 || self.s.index >= 65_536 && !self.is_exfat() {
            return self.no(Error::FolderFull);
        }
        // Whoever came here went through all that the folder has, which takes longer than one more cluster of zeros. So
        // only the first one is worth to come back for.
        self.take_clean(self.s.n[OPEN].cluster, first != 0)?;
        self.attach(OPEN)?;
        if self.s.n[OPEN].span.count > 0 && self.is_exfat() {
            let size = self.bytes_of(self.s.n[OPEN].count);
            (self.s.n[OPEN].size, self.s.n[OPEN].valid) = (size, size);
            self.plan_place(OPEN)?;
        }
        self.decide()?;
        self.settle()?;
        self.s.here = 0;
        Some(())
    }

    /// Takes a cluster for a folder, and fills it with zeros. It is loose then, and `last` is as in [`Volume::take`]. In
    /// pieces a large one is the spare one until it is ready, so that others can use the card.
    pub(crate) fn take_clean(&mut self, last: u32, in_one: bool) -> Option<()> {
        let size = 1 << self.s.shift;
        let in_one = in_one || !(B::IS_SHARED && self.in_pieces);
        if self.s.spare == 0 || !self.can_lead(last, self.s.spare) {
            self.take(last)?;
            let cluster = self.s.n[LOOSE].first;
            if in_one || size <= PIECE || self.s.spare != 0 {
                return self.zero(self.block_of(cluster), size);
            }
            (self.s.spare, self.s.clean, self.s.n[LOOSE]) = (cluster, 0, Node::NONE);
        }
        let first = self.s.spare;
        while self.s.clean < size {
            let count = PIECE.min(size - self.s.clean);
            self.zero(self.block_of(first) + self.s.clean, count)?;
            self.s.clean += count;
            if !in_one && self.s.clean < size {
                return self.no(Error::Unfinished);
            }
        }
        self.s.spare = 0;
        self.s.n[LOOSE] = Node { first, count: 1, cluster: first, solid: self.is_exfat(), ..Node::NONE };
        Some(())
    }

    /// Starts the entries of something new, with its dates.
    pub(crate) fn new_head(&mut self, attributes: u8) {
        let now = self.now.packed();
        self.s.e = [[0; ENTRY]; 4];
        let head = &mut self.s.e[HEAD];
        if self.s.is_exfat {
            head[4] = attributes;
            put_long(head, 8, now);
            put_long(head, 12, now);
            put_long(head, 16, now);
        } else {
            head[11] = attributes;
            put_long(head, 14, now);
            put_word(head, 18, now >> 16);
            put_long(head, 22, now);
        }
    }

    /// Says in an entry of the volume where a node is: in the first of FAT, and in the second of exFAT.
    fn set_place(&mut self, which: usize, node: usize) {
        let Node { first, size, valid, solid, .. } = self.s.n[node % NODES];
        let entry = &mut self.s.e[which % 4];
        if self.s.is_exfat {
            // It can have clusters, and they are in a row or not.
            entry[1] = 1 | u8::from(solid) << 1;
            put_wide(entry, 8, valid);
            put_long(entry, 20, first);
            put_wide(entry, 24, size);
        } else {
            put_word(entry, 20, first >> 16);
            put_word(entry, 26, first);
            put_long(entry, 28, size as u32);
        }
    }

    /// Adds to the plan that the file that the call is about has the name that is wanted, in the entries that were found
    /// for it. The rest of what it says is there already, except where it is.
    pub(crate) fn plan_new(&mut self) -> Option<()> {
        self.set_place(if self.is_exfat() { STREAM } else { HEAD }, IT);
        if self.is_exfat() {
            let sum = self.name_sum()?;
            (self.s.e[STREAM][0], self.s.e[STREAM][3]) = (STREAM_MARK, self.s.wanted_length as u8);
            put_word(&mut self.s.e[STREAM], 4, sum.into());
            (self.s.e[HEAD][0], self.s.e[HEAD][1]) = (FILE, self.s.room.count - 1);
            let mut sum = 0;
            for number in 0..self.s.room.count {
                sum = set_sum(sum, &self.new_entry(number), number == 0);
            }
            put_word(&mut self.s.e[HEAD], 2, sum.into());
        } else {
            self.s.e[HEAD][..11].copy_from_slice(&self.s.short.letters);
            self.s.e[HEAD][12] = self.s.short.small;
        }
        // Most names are short, and then the whole of them is in the plan, which spares the card a write.
        let (room, count) = (self.s.room, self.s.room.count);
        let in_plan = count <= IN_PLAN && room.place(0).0 == room.place(count - 1).0;
        for number in 0..count {
            let mut entry = self.new_entry(number);
            if in_plan {
                self.s.e[OTHER] = entry;
                self.plan_entry(room.place(number), OTHER)?;
                continue;
            }
            entry[0] = self.asleep(entry[0]);
            let (block, at) = room.place(number);
            // Nobody may find the end of the folder before one of these.
            if at == 0 {
                self.flush()?;
            }
            self.change(block)?.as_chunks_mut().0[at % 16] = entry;
        }
        if in_plan { Some(()) } else { self.plan_set(room, true) }
    }

    /// One of the entries of the file that is going to be there.
    fn new_entry(&self, number: u8) -> Raw {
        let (is_exfat, count) = (self.is_exfat(), self.s.room.count);
        let mut entry = [0; ENTRY];
        let part;
        if is_exfat {
            if number < 2 {
                return if number == 0 { self.s.e[HEAD] } else { self.s.e[STREAM] };
            }
            part = number - 2;
            entry[0] = LETTERS;
        } else {
            // The long name comes before the short one, its last part first.
            if number + 1 == count {
                return self.s.e[HEAD];
            }
            part = count - 2 - number;
            entry[0] = (part + 1) | if number == 0 { 0x40 } else { 0 };
            entry[11] = LONG_NAME;
            entry[13] = short_sum(&self.s.e[HEAD]);
        }
        for letter in 0..self.per_entry() {
            let at = usize::from(part) * self.per_entry() + letter;
            let value = if at < self.s.wanted_length {
                self.name[at % 256]
            } else if is_exfat || at == self.s.wanted_length {
                0
            } else {
                0xffff
            };
            put_word(&mut entry, self.letter_at(letter) % 31, value.into());
        }
        entry
    }

    /// The first byte of an entry once it is no longer in use.
    fn asleep(&self, first: u8) -> u8 {
        if self.is_exfat() { first & 0x7f } else { ERASED }
    }

    /// Adds to the plan that some entries wake up as what is new, or are no longer in use. The one that makes the others
    /// count is the first on exFAT and the last on FAT. It wakes up last, and goes first.
    pub(crate) fn plan_set(&mut self, span: Span, is_new: bool) -> Option<()> {
        for turn in 0..span.count {
            let number = if self.is_exfat() == is_new { span.count - 1 - turn } else { turn };
            let (block, at) = span.place(number);
            let new = if is_new { self.new_entry(number)[0] } else { 0 };
            let is_exfat = self.is_exfat();
            let word = self.plan_word(block, at * 8)?;
            word[0] = if is_new {
                new
            } else if is_exfat {
                word[0] & 0x7f
            } else {
                ERASED
            };
        }
        Some(())
    }

    /// Adds to the plan where a node is, how large it is, and that it changed just now.
    pub(crate) fn plan_place(&mut self, node: usize) -> Option<()> {
        let now = self.now.packed();
        let span = self.s.n[node % NODES].span;
        self.s.span = span;
        self.read_set()?;
        if !self.is_exfat() {
            self.set_place(HEAD, node);
            put_long(&mut self.s.e[HEAD], 22, now);
            return self.plan_entry(span.place(span.count.wrapping_sub(1)), HEAD);
        }
        self.set_place(STREAM, node);
        let head = &mut self.s.e[HEAD];
        put_long(head, 12, now);
        // The hundredths, and the time zone, which nobody here knows.
        (head[21], head[23]) = (0, 0);
        let mut sum = set_sum(set_sum(0, &self.s.e[HEAD], true), &self.s.e[STREAM], false);
        for number in 2..span.count {
            sum = set_sum(sum, self.entry(span.place(number))?, false);
        }
        put_word(&mut self.s.e[HEAD], 2, sum.into());
        self.plan_entry(span.place(0), HEAD)?;
        if span.place(1).1 == 0 {
            // The sum in the first block is about both, and a file with a wrong one is not there.
            self.turns_here();
        }
        self.plan_entry(span.place(1), STREAM)
    }

    /// The sum of the name that is wanted, with the large letters of the card itself. Only the letters past the English ones
    /// can differ from one card to another.
    fn name_sum(&mut self) -> Option<u16> {
        let length = self.s.wanted_length.min(255);
        let mut name = self.name;
        if name[..length].iter().all(|&letter| letter < 128) {
            name.iter_mut().for_each(|letter| *letter = upper(*letter));
        } else {
            let (mut letter, mut skips) = (0u32, false);
            for number in 0..self.s.letters_length / 2 {
                let block = self.block(LETTER_TABLE, number / 256, false)?;
                if block == 0 {
                    return self.no(Error::Corrupt);
                }
                let large = word(self.load(block)?, number as usize % 256 * 2);
                if core::mem::take(&mut skips) {
                    letter += large;
                } else if large == 0xffff && letter < 0xffff {
                    skips = true;
                } else {
                    for (place, &original) in name.iter_mut().zip(&self.name) {
                        if u32::from(original) == letter {
                            *place = large as u16;
                        }
                    }
                    letter += 1;
                }
            }
        }
        let mut sum = 0u16;
        for letter in &name[..length] {
            for byte in letter.to_le_bytes() {
                sum = sum.rotate_right(1).wrapping_add(byte.into());
            }
        }
        Some(sum)
    }

    /// Looks for the entry with the label of the card. Gives whether there is one.
    fn find_label(&mut self) -> Option<bool> {
        self.s.n[OPEN] = self.s.n[ROOT];
        (self.s.is_wanted, self.s.label) = (false, Span::NONE);
        self.start(0);
        while self.next()? {}
        Some(self.s.label.count > 0)
    }

    pub(crate) fn read_label(&mut self) -> Option<usize> {
        if !self.find_label()? {
            return Some(0);
        }
        let entry = *self.entry(self.s.label.place(0))?;
        if !self.is_exfat() {
            let mut length = 0;
            for (at, &letter) in entry[..11].iter().enumerate() {
                self.name[at] = from_code_page(if at == 0 && letter == 0x05 { ERASED } else { letter });
                if letter != b' ' {
                    length = at + 1;
                }
            }
            return Some(length);
        }
        self.read_letters(&entry, 0, usize::from(entry[1]).min(11));
        Some(usize::from(entry[1]).min(11))
    }

    pub(crate) fn set_label(&mut self, label: &str) -> Option<()> {
        let label = label.trim_end_matches(' ');
        self.s.e[OTHER] = match label_entry(self.is_exfat(), label) {
            Ok(entry) => entry,
            Err(error) => return self.no(error),
        };
        (self.s.needed, self.s.room) = (1, Span::NONE);
        let is_there = self.find_label()?;
        if label.is_empty() {
            if !is_there {
                return Some(());
            }
            self.s.e[OTHER] = *self.entry(self.s.label.place(0))?;
            self.s.e[OTHER][0] = self.asleep(self.s.e[OTHER][0]);
        } else {
            if !is_there {
                self.fill_room()?;
                self.s.label = self.s.room;
            }
            if !self.is_exfat() {
                put_long(&mut self.s.e[OTHER], 22, self.now.packed());
            }
        }
        self.plan_entry(self.s.label.place(0), OTHER)?;
        self.decide()
    }

    pub(crate) fn describe(&mut self, path: &str, info: &mut crate::Info) -> Option<()> {
        self.enter(path)?;
        if self.s.wanted_length == 0 {
            let modified = Stamp::EARLIEST;
            *info = crate::Info { is_folder: true, is_read_only: false, is_hidden: false, size: 0, modified };
            return Some(());
        }
        if !self.find()? {
            return self.no(Error::NotFound);
        }
        *info = self.info();
        Some(())
    }

    /// Makes something new with the name of a path: a folder, or a file with nothing in it.
    pub(crate) fn make(&mut self, path: &str, attributes: u8) -> Option<()> {
        let is_folder = attributes == FOLDER;
        self.enter_new(path, if is_folder { Error::Exists } else { Error::IsAFolder })?;
        self.make_new(attributes)
    }

    pub(crate) fn make_new(&mut self, attributes: u8) -> Option<()> {
        let is_folder = attributes == FOLDER;
        if self.make_room()? {
            return self.no(Error::Exists);
        }
        if is_folder {
            self.take_clean(0, false)?;
        }
        self.new_head(attributes);
        self.s.n[IT] = self.s.n[LOOSE];
        let mut size = self.bytes_of(self.s.n[LOOSE].count);
        if is_folder && !self.is_exfat() {
            // A folder of FAT starts with itself and with the one it is in, and has no size.
            size = 0;
            let here = self.block_of(self.s.n[LOOSE].first);
            let first = [self.s.n[LOOSE].first, self.above()];
            self.blank(here)?;
            for (number, first) in first.into_iter().enumerate() {
                let mut own = self.s.e[HEAD];
                own[..11].copy_from_slice(b".          ");
                if number == 1 {
                    own[1] = b'.';
                }
                put_word(&mut own, 20, first >> 16);
                put_word(&mut own, 26, first);
                *self.entry((here, number))? = own;
            }
        }
        if attributes & SYSTEM != 0 {
            size = BLOCK as u64;
        }
        (self.s.n[IT].size, self.s.n[IT].valid) = (size, size);
        self.plan_new()?;
        self.decide()
    }

    /// Deletes a file, or a folder that has nothing in it.
    pub(crate) fn delete_entry(&mut self, path: &str) -> Option<()> {
        self.find_path(path, Error::IsAFolder)?;
        self.check_free()?;
        self.check_open()?;
        let span = self.s.span;
        if self.is_folder() {
            self.go_in()?;
            if self.next()? {
                return self.no(Error::NotEmpty);
            }
            self.hand(OPEN, BEFORE);
        } else {
            // When it does not say where it is, nothing is freed.
            let _ = self.take_up(BEFORE);
        }
        self.plan_set(span, false)?;
        self.decide()
    }

    /// Whether the file that was found says that it is only for reading.
    pub(crate) fn check_open(&mut self) -> Option<()> {
        if self.attributes() & READ_ONLY != 0 { self.no(Error::Protected) } else { Some(()) }
    }

    /// Gives a file or folder another name, in the same folder or in another one.
    pub(crate) fn rename_entry(&mut self, from: &str, to: &str, replaces: bool) -> Option<()> {
        self.check_root(from, Error::Inside)?;
        self.check_new(to, Error::Exists)?;
        self.find_path(from, Error::Inside)?;
        self.check_free()?;
        self.take_up(IT)?;
        let (span, above, is_folder) = (self.s.span, self.above(), self.is_folder());
        self.s.barred = span;
        self.enter(to)?;
        if self.make_room()? {
            if !replaces {
                return self.no(Error::Exists);
            }
            self.check_free()?;
            if is_folder || self.is_folder() {
                return self.no(Error::IsAFolder);
            }
            self.check_open()?;
            let _ = self.take_up(BEFORE);
            self.s.n[IT].span = self.s.span;
            self.plan_place(IT)?;
        } else {
            self.s.span = span;
            self.read_set()?;
            self.plan_new()?;
        }
        // From here on, two names lead to the same clusters, and whoever deletes one hurts the other.
        self.turns_here();
        self.plan_set(span, false)?;
        if is_folder && !self.is_exfat() && self.above() != above {
            let place = (self.block_of(self.s.n[IT].first), 1);
            self.s.e[OTHER] = *self.entry(place)?;
            if self.s.e[OTHER][..2] == *b".." {
                let above = self.above();
                put_word(&mut self.s.e[OTHER], 20, above >> 16);
                put_word(&mut self.s.e[OTHER], 26, above);
                self.plan_entry(place, OTHER)?;
            }
        }
        self.decide()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short(name: &str) -> ([u8; 11], bool) {
        let short = Short::new(&name.encode_utf16().collect::<Vec<_>>());
        (if short.is_whole { short.letters } else { short.numbered(0) }, short.is_whole)
    }

    #[test]
    fn a_short_name_is_what_windows_makes() {
        assert_eq!(short("tv.ir"), (*b"TV      IR ", true));
        assert_eq!(short("README"), (*b"README     ", true));
        assert_eq!(short("Tv.ir"), (*b"TV~1    IR ", false));
        assert_eq!(short("a long name.with.dots"), (*b"ALONGN~1DOT", false));
        assert_eq!(short("portão.sub"), (*b"PORT_O~1SUB", false));
        assert_eq!(short(".int"), (*b"INT~1      ", false));
        assert_eq!(short("日本"), (*b"__~1       ", false));
        assert_eq!(short("a🐬b"), (*b"A_B~1      ", false));
    }
}
