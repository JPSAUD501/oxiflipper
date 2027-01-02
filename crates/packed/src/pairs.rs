// SPDX-License-Identifier: GPL-3.0-only

//! Words that are read by a person, each letter with the one that often comes after it in one byte.
//!
//! What a person reads is half of what a program of this size says, and no two sentences are the same. But "ar" and "to"
//! are in most of them, and "cart" in many. So a byte that is no letter of a text is a pair: two letters, or a letter and
//! a pair, or two pairs. A list of such pairs, [`Pairs`], makes half of every text and takes two bytes for each.
//!
//! Nobody can show a text like that, so it is read into a [`Room`] on the stack of whoever shows it, and is gone with that.
//!
//! ```
//! use oxiflipper_packed::{Letters, Pairs, Room, Texts, pairs, texts};
//!
//! static PAIRS: Pairs = pairs!["ã"; "a" "r", "ã" "o", "c" "ar", "car" "t"];
//! static WORDS: Texts = texts!(PAIRS, ["cartão", "carta"]);
//!
//! let mut letters = [0; 32];
//! let room = Letters::new(&mut letters);
//! assert_eq!((room.read(&WORDS, 0), room.read(&WORDS, 1)), ("cartão", "carta"));
//! ```

use core::cell::Cell;

/// The first byte that is a pair. They go on from 255 with 0, up to the first letter of ASCII, so a line end and what is
/// not ASCII are in the list of pairs, too, as letters of their own.
const FIRST: u8 = 0x80;
const MOST: usize = 0x100 - FIRST as usize + b' ' as usize;
/// What a text can be: more than a display has room for, and as much as a drawing of letters takes.
const LONGEST: usize = 2_048;

/// The pairs that texts are written with: see [`pairs!`](crate::pairs!).
pub struct Pairs {
    halves: &'static [[u8; 2]],
    /// How many of them are not two halves, but the bytes of one letter.
    letters: usize,
}

/// Whether the two are this text.
const fn joins([one, other]: [&str; 2], text: &str) -> bool {
    match text.as_bytes().split_at_checked(one.len()) {
        Some((start, end)) => is_same(one.as_bytes(), start) && is_same(other.as_bytes(), end),
        None => false,
    }
}

const fn is_same(one: &[u8], other: &[u8]) -> bool {
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == one.len() && at == other.len()
}

const fn is_plain(byte: u8) -> bool {
    byte >= b' ' && byte < FIRST
}

/// How many letters a text has.
#[doc(hidden)]
pub const fn count(text: &str) -> usize {
    let (mut count, mut at) = (0, 0);
    while at < text.len() {
        at += if text.as_bytes()[at] < FIRST { 1 } else { 2 };
        count += 1;
    }
    count
}

/// The byte of the pair at this place in the list.
const fn code_at(at: usize) -> u8 {
    FIRST.wrapping_add(at as u8)
}

impl Pairs {
    #[doc(hidden)]
    pub const fn halves<const COUNT: usize>(letters: &str, pairs: &[[&str; 2]]) -> [[u8; 2]; COUNT] {
        assert!(COUNT <= MOST, "there are no more bytes for a pair");
        let (mut halves, mut at, mut from) = ([[0; 2]; COUNT], 0, 0);
        while from < letters.len() {
            let byte = letters.as_bytes()[from];
            assert!(!is_plain(byte) && byte < 0xe0, "a letter of one byte needs no place, and one of three has none");
            halves[at] = if byte < FIRST { [byte, 0] } else { [byte, letters.as_bytes()[from + 1]] };
            from += if byte < FIRST { 1 } else { 2 };
            at += 1;
        }
        let first = at;
        while at < COUNT {
            let [one, other] = pairs[at - first];
            halves[at] = [Self::half(&halves, pairs, [first, at], one), Self::half(&halves, pairs, [first, at], other)];
            at += 1;
        }
        halves
    }

    /// The byte of what is a letter or one of the pairs before this one.
    const fn half(halves: &[[u8; 2]], pairs: &[[&str; 2]], [first, before]: [usize; 2], text: &str) -> u8 {
        let bytes = text.as_bytes();
        if bytes.len() == 1 && is_plain(bytes[0]) {
            return bytes[0];
        }
        let mut at = 0;
        while at < before {
            let is_it = if at < first {
                halves[at][0] == bytes[0]
                    && bytes.len() == 1 + (halves[at][1] != 0) as usize
                    && (bytes.len() == 1 || halves[at][1] == bytes[1])
            } else {
                joins(pairs[at - first], text)
            };
            if is_it {
                return code_at(at);
            }
            at += 1;
        }
        panic!("a half of a pair is no letter and no pair before it")
    }

    #[doc(hidden)]
    pub const fn new(letters: &str, halves: &'static [[u8; 2]]) -> Self {
        Self { halves, letters: count(letters) }
    }

    /// Reads what was packed with these, and says how long it is, also when it had no room.
    pub fn read(&self, packed: &[u8], to: &mut [u8]) -> usize {
        let mut written = Written { to, length: 0 };
        for &code in packed {
            self.put(code, &mut written);
        }
        written.length
    }

    /// How long the longest pair is.
    pub const fn longest(&self) -> usize {
        let (mut lengths, mut longest, mut at) = ([1; 0x100], 1, 0);
        while at < self.halves.len() {
            let [one, other] = self.halves[at];
            let length = if at < self.letters {
                1 + (other != 0) as usize
            } else {
                lengths[one as usize] + lengths[other as usize]
            };
            lengths[code_at(at) as usize] = length;
            if length > longest {
                longest = length;
            }
            at += 1;
        }
        longest
    }

    /// Writes what this byte says.
    fn put(&self, mut code: u8, to: &mut Written<'_>) {
        loop {
            let at = usize::from(code.wrapping_sub(FIRST));
            let Some(&[one, other]) = self.halves.get(at) else { return to.put(code) };
            if at < self.letters {
                to.put(one);
                if other != 0 {
                    to.put(other);
                }
                return;
            }
            // Each half comes before its pair in the list, so this has an end.
            self.put(one, to);
            code = other;
        }
    }
}

struct Written<'t> {
    to: &'t mut [u8],
    length: usize,
}

impl Written<'_> {
    fn put(&mut self, letter: u8) {
        if let Some(place) = self.to.get_mut(self.length) {
            *place = letter;
        }
        // What has no room is counted, too, so that whoever looks knows of it.
        self.length += 1;
    }
}

/// How many bytes are between two starts is not known, so this is how many texts are.
const STEP: usize = 16;

/// A list of texts that are written with [`Pairs`]: see [`texts!`](crate::texts!).
pub struct Texts {
    pairs: &'static Pairs,
    /// Each with its length before it.
    rows: &'static [u8],
    /// Where every one of [`STEP`] begins. The others are a few texts from there.
    starts: &'static [u16],
}

/// A text while it is packed.
#[doc(hidden)]
pub struct Packing {
    codes: [u8; LONGEST],
    length: usize,
}

/// Where the pair of two bytes is in the list, counted from 1, or 0 when it is not in there.
#[doc(hidden)]
pub type Ranks = [[u16; 0x100]; 0x100];

impl Packing {
    pub const fn of(text: &str, pairs: &Pairs, ranks: &Ranks) -> Self {
        let text = text.as_bytes();
        let (mut to, mut at) = (Self { codes: [0; LONGEST], length: 0 }, 0);
        while at < text.len() {
            let byte = text[at];
            let (code, length) = if is_plain(byte) { (byte, 1) } else { pairs.letter(text, at) };
            to.codes[to.length] = code;
            to.length += 1;
            at += length;
        }
        while to.join_first(ranks) {}
        to
    }

    pub const fn codes(&self) -> &[u8] {
        self.codes.split_at(self.length).0
    }

    /// Puts the pair that is the first in the list in the place of its halves, wherever they are.
    const fn join_first(&mut self, ranks: &Ranks) -> bool {
        let (mut first, mut at) = (0, 1);
        while at < self.length {
            let rank = ranks[self.codes[at - 1] as usize][self.codes[at] as usize];
            if rank != 0 && (first == 0 || rank < first) {
                first = rank;
            }
            at += 1;
        }
        if first == 0 {
            return false;
        }
        let (mut from, mut to) = (0, 0);
        while from < self.length {
            let is_it =
                from + 1 < self.length && ranks[self.codes[from] as usize][self.codes[from + 1] as usize] == first;
            self.codes[to] = if is_it { code_at(first as usize - 1) } else { self.codes[from] };
            from += if is_it { 2 } else { 1 };
            to += 1;
        }
        self.length = to;
        true
    }
}

impl Pairs {
    const fn letter(&self, text: &[u8], from: usize) -> (u8, usize) {
        let mut at = 0;
        while at < self.letters {
            let [one, other] = self.halves[at];
            if one == text[from] && (other == 0 || from + 1 < text.len() && other == text[from + 1]) {
                return (code_at(at), if other == 0 { 1 } else { 2 });
            }
            at += 1;
        }
        panic!("a letter that is not ASCII is missing in the list of pairs")
    }

    #[doc(hidden)]
    pub const fn ranks(&self) -> Ranks {
        let (mut ranks, mut at) = ([[0; 0x100]; 0x100], self.letters);
        while at < self.halves.len() {
            let [one, other] = self.halves[at];
            ranks[one as usize][other as usize] = at as u16 + 1;
            at += 1;
        }
        ranks
    }
}

impl Texts {
    #[doc(hidden)]
    pub const fn starts_of(texts: usize) -> usize {
        texts.div_ceil(STEP)
    }

    /// The rows, and where the texts begin. What has no room is only counted.
    #[doc(hidden)]
    pub const fn pack<const ROOM: usize, const STARTS: usize>(
        pairs: &Pairs,
        list: &[&str],
    ) -> ([u8; ROOM], [u16; STARTS], usize) {
        let ranks = pairs.ranks();
        let (mut rows, mut starts, mut length, mut at) = ([0; ROOM], [0; STARTS], 0, 0);
        while at < list.len() {
            if at % STEP == 0 && at / STEP < STARTS {
                assert!(length <= u16::MAX as usize, "the list is too long, so make two of it");
                starts[at / STEP] = length as u16;
            }
            let text = Packing::of(list[at], pairs, &ranks);
            let text = text.codes();
            assert!(text.len() <= u8::MAX as usize, "a text of the list is too long");
            if length < ROOM {
                rows[length] = text.len() as u8;
                let mut code = 0;
                while code < text.len() {
                    rows[length + 1 + code] = text[code];
                    code += 1;
                }
            }
            length += 1 + text.len();
            at += 1;
        }
        (rows, starts, length)
    }

    #[doc(hidden)]
    pub const fn new(pairs: &'static Pairs, rows: &'static [u8], starts: &'static [u16]) -> Self {
        Self { pairs, rows, starts }
    }

    /// The bytes of one of them. There are none for one that is not in the list.
    fn row(&self, at: usize) -> &'static [u8] {
        let start = self.starts.get(at / STEP).copied().unwrap_or(u16::MAX);
        let (mut rows, mut left) = (self.rows.get(usize::from(start)..).unwrap_or_default(), at % STEP);
        loop {
            let [length, after @ ..] = rows else { return &[] };
            let Some((text, after)) = after.split_at_checked(usize::from(*length)) else { return &[] };
            if left == 0 {
                return text;
            }
            (rows, left) = (after, left - 1);
        }
    }

    pub fn is_empty_at(&self, at: usize) -> bool {
        self.row(at).is_empty()
    }
}

/// Where texts are read into: [`Letters`]. It is a trait so that whoever borrows one can also borrow it for less long,
/// which the compiler does not allow for a [`Cell`] with a `&mut` in it.
pub trait Room {
    /// Reads a text. It stays for as long as the room, and takes its place there.
    fn read(&self, texts: &Texts, at: usize) -> &str;

    /// Lends what is free, and has it again after that: for the rows of a list, which come as often as the list likes.
    fn lend(&self, to: &mut dyn FnMut(&dyn Room));
}

/// Some bytes, such as on the stack, that are given away from the first to the last.
pub struct Letters<'r> {
    free: Cell<&'r mut [u8]>,
}

impl<'r> Letters<'r> {
    pub const fn new(room: &'r mut [u8]) -> Self {
        Self { free: Cell::new(room) }
    }
}

impl Room for Letters<'_> {
    #[inline(never)]
    fn read(&self, texts: &Texts, at: usize) -> &str {
        let to = self.free.take();
        let length = texts.pairs.read(texts.row(at), to);
        debug_assert!(length <= to.len(), "there are more words on this screen than there is room for");
        let (text, free) = to.split_at_mut_checked(length).unwrap_or_default();
        self.free.set(free);
        str::from_utf8(text).unwrap_or_default()
    }

    fn lend(&self, to: &mut dyn FnMut(&dyn Room)) {
        let free = self.free.take();
        to(&Letters::new(&mut *free));
        self.free.set(free);
    }
}

/// Makes [`Pairs`]. First come the letters that are not ASCII, and then the two halves of each pair: each is a letter, or a
/// pair before it. Which ones are worth it, `scripts/pairs.py` knows.
#[macro_export]
macro_rules! pairs {
    [$letters:literal; $($one:literal $other:literal),* $(,)?] => {
        const {
            const PAIRS: &[[&str; 2]] = &[$([$one, $other]),*];
            const HALVES: [[u8; 2]; $crate::count($letters) + PAIRS.len()] = $crate::Pairs::halves($letters, PAIRS);
            $crate::Pairs::new($letters, &HALVES)
        }
    };
}

/// Makes the [`Texts`] of a list, when the program compiles. Nothing of the list itself is in the program.
#[macro_export]
macro_rules! texts {
    ($pairs:path, $list:expr) => {
        const {
            const THIS_LIST: &[&str] = &$list;
            const LENGTH: usize = $crate::Texts::pack::<0, 0>(&$pairs, THIS_LIST).2;
            const PACKED: ([u8; LENGTH], [u16; $crate::Texts::starts_of(THIS_LIST.len())], usize) =
                $crate::Texts::pack(&$pairs, THIS_LIST);
            $crate::Texts::new(&$pairs, &PACKED.0, &PACKED.1)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{Letters, Pairs, Room, Texts};

    static PAIRS: Pairs = pairs!["\nã\u{a0}"; "a" "a", "aa" "aa", "ã" "o", "aa" "ão", "ão" "\n", "~" "\u{a0}", "a" " "];
    const LIST: [&str; 21] = [
        "",
        "a",
        "aa",
        "aaa",
        "aaaa",
        "aaaaa",
        "aaaaaaaaa",
        "ã",
        "ãã",
        "ão",
        "aaão\n",
        "\n\n",
        "não, a ~\u{a0}~",
        "",
        "zz",
        "a a ",
        "the first after a start",
        "aã",
        "",
        "the last",
        "",
    ];
    static TEXTS: Texts = texts!(PAIRS, LIST);

    #[test]
    fn what_was_packed_is_read_again() {
        for (at, text) in LIST.into_iter().enumerate() {
            let mut letters = [0; 32];
            assert_eq!(Letters::new(&mut letters).read(&TEXTS, at), text);
            assert_eq!(TEXTS.is_empty_at(at), text.is_empty());
        }
        assert!(TEXTS.is_empty_at(LIST.len()) && TEXTS.is_empty_at(1_000));
        assert!(TEXTS.rows.len() < 92, "{} bytes", TEXTS.rows.len());
    }

    #[test]
    fn what_is_lent_is_free_again() {
        let mut letters = [0; 24];
        let room = Letters::new(&mut letters);
        let first = room.read(&TEXTS, 9);
        for _ in 0..5 {
            room.lend(&mut |row| assert_eq!((row.read(&TEXTS, 6), row.read(&TEXTS, 6)), ("aaaaaaaaa", "aaaaaaaaa")));
        }
        assert_eq!((first, room.read(&TEXTS, 19)), ("ão", "the last"));
    }
}
