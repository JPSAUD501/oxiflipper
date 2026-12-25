// SPDX-License-Identifier: GPL-3.0-only

use crate::Outside;
use crate::buffer::Buffer;

/// How deep a value can be. One that is deeper is wrong.
const DEEPEST: usize = 64;
/// How many steps a path can have.
const LONGEST: usize = 8;

/// Goes through JSON that comes in pieces of any size, and takes out the values at some paths. It keeps none of the text
/// but the value that it reads, of which `ROOM` bytes fit.
///
/// A path is its keys with `/` between them. In a list a key is the place, from 0, and `*` is every member of a list or
/// an object:
///
/// ```
/// # use oxiflipper_flipper_http::{Found, Reader, Value};
/// let mut reader = Reader::<2, 32>::new(["feed/*/username", "slip/advice"]);
/// let mut piece: &[u8] = br#"{"feed":[{"id":7}, {"username":"ana"}]}"#;
/// while let Some(Found { path, at, value }) = reader.next(&mut piece) {
///     assert!((path, at) == (0, 1) && matches!(value, Value::Text(name) if name.text() == Some("ana")));
/// }
/// assert!(reader.is_whole());
/// ```
///
/// What is asked for and not there is never found, so whoever needs it starts without it. A number with nothing around
/// it has no end that could be seen, so it is not found either.
pub struct Reader<'p, const PATHS: usize, const ROOM: usize> {
    paths: [Path<'p>; PATHS],
    state: State,
    /// How many lists and objects are open, and which of them are lists, the innermost in the lowest bit.
    depth: usize,
    lists: u64,
    /// How many members came before this one, in each of the first that are open.
    counts: [u16; LONGEST],
    /// The path of the value that is being read, when somebody asked for it.
    wanted: Option<usize>,
    value: Buffer<ROOM>,
    escape: Escape,
    /// The first half of a letter that is written as two codes.
    half: Option<u16>,
}

/// A value that was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found<'a> {
    /// Which of the paths leads to it.
    pub path: usize,
    /// The place of the member that the first `*` of the path stands for. What belongs together has the same one, also
    /// when something is missing in the member before.
    pub at: u16,
    pub value: Value<'a>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Value<'a> {
    Text(Outside<'a>),
    /// As it is written. One that is cut is another number, so it is of no use.
    Number(Outside<'a>),
    Switch(bool),
    Null,
}

struct Path<'p> {
    keys: &'p str,
    length: usize,
    /// How many of its steps lead to where the reader is.
    matched: usize,
    /// What is still to come of the key that is being read, for as long as it is the right one.
    rest: Option<&'p [u8]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Value,
    /// A list began, so it can also be over.
    FirstValue,
    Key,
    FirstKey,
    InKey,
    Colon,
    InText,
    InNumber,
    /// What is still to come of `true`, `false` or `null`.
    InWord(&'static [u8], Word),
    After,
    Whole,
    Wrong,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Word {
    Switch(bool),
    Null,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Escape {
    None,
    Began,
    Code { digits: u8, code: u16 },
}

enum Kind {
    Text,
    Number,
    Word(Word),
}

impl<'p, const PATHS: usize, const ROOM: usize> Reader<'p, PATHS, ROOM> {
    /// A path has at most eight steps, and "" is the whole value.
    pub fn new(paths: [&'p str; PATHS]) -> Self {
        Self {
            paths: paths.map(|keys| {
                let length = if keys.is_empty() { 0 } else { keys.split('/').count() };
                debug_assert!(length <= LONGEST, "nothing is ever found at a path that is so long");
                Path { keys, length, matched: 0, rest: None }
            }),
            state: State::Value,
            depth: 0,
            lists: 0,
            counts: [0; LONGEST],
            wanted: None,
            value: Buffer::new(),
            escape: Escape::None,
            half: None,
        }
    }

    /// Reads up to the next value that was asked for, and takes what it read off `text`. None is that all was read.
    pub fn next(&mut self, text: &mut &[u8]) -> Option<Found<'_>> {
        let (path, kind) = loop {
            let (&byte, rest) = text.split_first()?;
            // The end of a number is what comes after it.
            if self.state == State::InNumber && !is_of_number(byte) {
                self.state = self.after();
                if let Some(path) = self.wanted.take() {
                    break (path, Kind::Number);
                }
                continue;
            }
            *text = rest;
            if let Some(found) = self.step(byte) {
                break found;
            }
        };
        self.value.close();
        let star = self.paths[path].keys.split('/').position(|key| key == "*");
        Some(Found {
            path,
            at: star.and_then(|star| self.counts.get(star).copied()).unwrap_or(0),
            value: match kind {
                Kind::Text => Value::Text(self.value.outside()),
                Kind::Number => Value::Number(self.value.outside()),
                Kind::Word(Word::Switch(is_on)) => Value::Switch(is_on),
                Kind::Word(Word::Null) => Value::Null,
            },
        })
    }

    /// The value came to its end. Without that, there may have been more.
    pub fn is_whole(&self) -> bool {
        self.state == State::Whole
    }

    /// It is no JSON, and nothing more will be found. Many servers answer with a page when something is wrong.
    pub fn is_wrong(&self) -> bool {
        self.state == State::Wrong
    }

    fn step(&mut self, byte: u8) -> Option<(usize, Kind)> {
        match self.state {
            State::InText | State::InKey => return self.letter(byte),
            State::InNumber => self.keep(&[byte]),
            State::InWord(rest, word) => match rest.strip_prefix(&[byte]) {
                Some([]) => {
                    self.state = self.after();
                    return self.wanted.take().map(|path| (path, Kind::Word(word)));
                }
                Some(rest) => self.state = State::InWord(rest, word),
                None => self.state = State::Wrong,
            },
            State::Wrong => {}
            _ if matches!(byte, b' ' | b'\t' | b'\r' | b'\n') => {}
            State::FirstValue if byte == b']' => self.leave(true),
            State::Value | State::FirstValue => self.begin(byte),
            State::FirstKey if byte == b'}' => self.leave(false),
            State::Key | State::FirstKey if byte == b'"' => {
                self.state = State::InKey;
                let depth = self.depth;
                self.paths.iter_mut().for_each(|path| path.rest = path.step(depth).map(str::as_bytes));
            }
            State::Colon if byte == b':' => self.state = State::Value,
            State::After if byte == b',' => {
                if let Some(count) = self.counts.get_mut(self.depth - 1) {
                    *count = count.saturating_add(1);
                }
                self.forget();
                self.state = if self.is_list() { State::Value } else { State::Key };
                self.arrive();
            }
            State::After if matches!(byte, b']' | b'}') => self.leave(byte == b']'),
            _ => self.state = State::Wrong,
        }
        None
    }

    fn begin(&mut self, byte: u8) {
        let depth = self.depth;
        self.wanted = self.paths.iter().position(|path| path.length == depth && path.matched == depth);
        // Of the value before, nothing may be left in an empty text.
        self.value.close();
        self.value.push(&[]);
        self.state = match byte {
            b'"' => State::InText,
            b'{' | b'[' => return self.enter(byte == b'['),
            b't' => State::InWord(b"rue", Word::Switch(true)),
            b'f' => State::InWord(b"alse", Word::Switch(false)),
            b'n' => State::InWord(b"ull", Word::Null),
            b'-' | b'0'..=b'9' => {
                self.state = State::InNumber;
                return self.keep(&[byte]);
            }
            _ => State::Wrong,
        };
    }

    fn enter(&mut self, is_list: bool) {
        self.wanted = None;
        if self.depth == DEEPEST {
            self.state = State::Wrong;
            return;
        }
        self.depth += 1;
        self.lists = self.lists << 1 | u64::from(is_list);
        if let Some(count) = self.counts.get_mut(self.depth - 1) {
            *count = 0;
        }
        self.state = if is_list { State::FirstValue } else { State::FirstKey };
        self.arrive();
    }

    fn leave(&mut self, is_list: bool) {
        if self.is_list() != is_list {
            self.state = State::Wrong;
            return;
        }
        self.forget();
        self.depth -= 1;
        self.lists >>= 1;
        self.state = self.after();
    }

    fn after(&self) -> State {
        if self.depth == 0 { State::Whole } else { State::After }
    }

    fn is_list(&self) -> bool {
        self.lists & 1 == 1
    }

    /// The member is over, and with it the last step of the paths that led to it.
    fn forget(&mut self) {
        let before = self.depth - 1;
        self.paths.iter_mut().for_each(|path| path.matched = path.matched.min(before));
    }

    /// At a member of a list, which is known by its place alone.
    fn arrive(&mut self) {
        let (true, Some(&count)) = (self.is_list(), self.counts.get(self.depth - 1)) else { return };
        let depth = self.depth;
        for path in &mut self.paths {
            let is_right = path.step(depth).is_some_and(|step| step == "*" || step.parse() == Ok(count));
            path.matched += usize::from(is_right);
        }
    }

    fn letter(&mut self, byte: u8) -> Option<(usize, Kind)> {
        match (self.escape, byte) {
            (Escape::None, b'\\') => self.escape = Escape::Began,
            (Escape::None, b'"') => {
                self.lose_half();
                if self.state == State::InText {
                    self.state = self.after();
                    return self.wanted.take().map(|path| (path, Kind::Text));
                }
                let depth = self.depth;
                for path in &mut self.paths {
                    let is_right = path.rest.is_some_and(<[u8]>::is_empty) || path.step(depth) == Some("*");
                    path.matched += usize::from(is_right);
                }
                self.state = State::Colon;
            }
            (Escape::None, _) => {
                self.lose_half();
                self.keep(&[byte]);
            }
            (Escape::Began, b'u') => self.escape = Escape::Code { digits: 0, code: 0 },
            (Escape::Began, _) => {
                self.escape = Escape::None;
                self.lose_half();
                match byte {
                    b'"' | b'\\' | b'/' => self.keep(&[byte]),
                    b'b' => self.keep(b"\x08"),
                    b'f' => self.keep(b"\x0C"),
                    b'n' => self.keep(b"\n"),
                    b'r' => self.keep(b"\r"),
                    b't' => self.keep(b"\t"),
                    _ => self.state = State::Wrong,
                }
            }
            (Escape::Code { digits, code }, _) => match char::from(byte).to_digit(16) {
                Some(digit) => {
                    let code = code << 4 | digit as u16;
                    self.escape = Escape::Code { digits: digits + 1, code };
                    if digits == 3 {
                        self.escape = Escape::None;
                        self.code(code);
                    }
                }
                None => self.state = State::Wrong,
            },
        }
        None
    }

    fn code(&mut self, code: u16) {
        match (self.half, code) {
            (Some(half), 0xDC00..=0xDFFF) => {
                self.half = None;
                let both = 0x10000 + (u32::from(half - 0xD800) << 10) + u32::from(code - 0xDC00);
                self.put(char::from_u32(both));
            }
            (_, 0xD800..=0xDBFF) => {
                self.lose_half();
                self.half = Some(code);
            }
            _ => {
                self.lose_half();
                self.put(char::from_u32(u32::from(code)));
            }
        }
    }

    /// The first half of a letter without the second is no letter.
    fn lose_half(&mut self) {
        if self.half.take().is_some() {
            self.put(None);
        }
    }

    fn put(&mut self, letter: Option<char>) {
        self.keep(letter.unwrap_or(char::REPLACEMENT_CHARACTER).encode_utf8(&mut [0; 4]).as_bytes());
    }

    fn keep(&mut self, bytes: &[u8]) {
        if self.state == State::InKey {
            self.paths.iter_mut().for_each(|path| path.rest = path.rest.and_then(|rest| rest.strip_prefix(bytes)));
        } else if self.wanted.is_some() {
            self.value.push(bytes);
        }
    }
}

impl<'p> Path<'p> {
    /// Its step at this depth, when all those before it lead here.
    fn step(&self, depth: usize) -> Option<&'p str> {
        let is_on_the_way = self.matched + 1 == depth && self.length >= depth;
        is_on_the_way.then(|| self.keys.split('/').nth(depth - 1)).flatten()
    }
}

const fn is_of_number(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
}
