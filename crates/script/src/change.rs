// SPDX-License-Identifier: GPL-3.0-only

//! A new text or buffer whose bytes are those of another one, each of them changed in the same way. First it finds how long
//! that is, and then it writes it.

use core::ops::ControlFlow;

use crate::fault::Raised;
use crate::machine::Machine;
use crate::text::{COUNTED, Letters, bytes_of, letter_at, letter_size};
use crate::value::Value;
use crate::word::Word;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    /// Two bytes are a unit.
    Units,
    /// Each byte is a unit.
    Bytes,
    /// UTF-8 becomes letters, with [`WRONG`] in the place of what is none.
    Decode,
    /// Letters become UTF-8 in a buffer, with [`WRONG`] in the place of half a letter.
    Encode,
    /// Letters become what stands between the quotes of a text in JSON.
    Quote,
    /// The way back, up to the quote at the end.
    Unquote,
}

/// What is written for bytes that are no letter.
const WRONG: Piece = Piece { used: 1, bytes: [0xef, 0xbf, 0xbd, 0, 0, 0], size: 3, is_wrong: true };
/// The letters that have a short name in JSON, and those names.
const NAMED: [(u8, u8); 7] =
    [(b'"', b'"'), (b'\\', b'\\'), (8, b'b'), (12, b'f'), (b'\n', b'n'), (b'\r', b'r'), (b'\t', b't')];

/// What some bytes became.
struct Piece {
    used: usize,
    bytes: [u8; 6],
    size: usize,
    is_wrong: bool,
}

impl Piece {
    fn new(used: usize, from: &[u8]) -> Self {
        let mut bytes = [0; 6];
        bytes.iter_mut().zip(from).for_each(|(place, byte)| *place = *byte);
        Self { used, bytes, size: from.len(), is_wrong: false }
    }

    /// A unit that took so many bytes. If it is the first half of a letter and the other one comes next, it is that letter.
    fn unit(used: usize, unit: u16, next: Option<u16>) -> Self {
        match (unit, next) {
            (0xd800..=0xdbff, Some(next @ 0xdc00..=0xdfff)) => {
                let letter = 0x1_0000 + ((unit as u32 & 0x3ff) << 10 | next as u32 & 0x3ff);
                let part = |down: u32| 0x80 | (letter >> down) as u8 & 0x3f;
                Self::new(2 * used, &[0xf0 | (letter >> 18) as u8, part(12), part(6), part(0)])
            }
            _ => {
                let (bytes, size) = bytes_of(unit);
                Self::new(used, bytes.get(..size).unwrap_or_default())
            }
        }
    }
}

/// The unit that is written as `\u` and four digits.
fn escaped(text: &[u8]) -> Option<u16> {
    let digits = text.strip_prefix(b"\\u")?.get(..4)?;
    digits.iter().try_fold(0, |unit, digit| Some(unit << 4 | (*digit as char).to_digit(16)? as u16))
}

impl Change {
    /// What the next bytes become. It breaks at the end, and says whether that is a wrong one.
    fn next(self, rest: &[u8]) -> ControlFlow<bool, Piece> {
        let Some(&first) = rest.first() else { return ControlFlow::Break(self == Self::Unquote) };
        let whole = letter_size(rest);
        let is_half = matches!(rest, [0xed, 0xa0..=0xff, ..]);
        let same = || Piece::new(whole.unwrap_or(1), rest.get(..whole.unwrap_or(1)).unwrap_or_default());
        ControlFlow::Continue(match self {
            Self::Units => {
                let mut units = rest.chunks(2).map(|unit| {
                    u16::from_le_bytes([unit.first().copied().unwrap_or(0), unit.get(1).copied().unwrap_or(0)])
                });
                Piece::unit(2, units.next().unwrap_or(0), units.next())
            }
            Self::Bytes => Piece::unit(1, first as u16, None),
            Self::Decode => match whole {
                Ok(_) if !is_half => same(),
                Ok(_) => WRONG,
                Err(used) => Piece { used, ..WRONG },
            },
            Self::Encode if is_half => Piece { used: 3, ..WRONG },
            Self::Encode => same(),
            Self::Quote => match NAMED.iter().find(|(letter, _)| *letter == first) {
                Some((_, name)) => Piece::new(1, &[b'\\', *name]),
                None if first < 0x20 || is_half => {
                    let digit = |down: u32| b"0123456789abcdef"[(letter_at(rest, 0) >> down & 0xf) as usize];
                    let used = if is_half { 3 } else { 1 };
                    Piece::new(used, &[b'\\', b'u', digit(12), digit(8), digit(4), digit(0)])
                }
                None => same(),
            },
            Self::Unquote => match (first, rest.get(1)) {
                (b'"', _) => return ControlFlow::Break(false),
                (b'\\', Some(b'/')) => Piece::new(2, b"/"),
                (b'\\', Some(b'u')) => match escaped(rest) {
                    Some(unit) => Piece::unit(6, unit, rest.get(6..).and_then(escaped)),
                    None => return ControlFlow::Break(true),
                },
                (b'\\', Some(name)) => match NAMED.iter().find(|(_, named)| named == name) {
                    Some((letter, _)) => Piece::new(2, &[*letter]),
                    None => return ControlFlow::Break(true),
                },
                (0..0x20 | b'\\', _) => return ControlFlow::Break(true),
                _ => same(),
            },
        })
    }
}

/// What something was changed into, where that ended in the old bytes, and whether some of them were wrong.
pub(crate) struct Changed {
    pub value: Value,
    pub end: usize,
    pub is_wrong: bool,
}

const IS_WRONG: i32 = 1;
const IS_WIDE: i32 = 2;
const SIZE: u32 = 2;

impl Machine<'_> {
    /// Changes the bytes of a text or a buffer, from one on.
    pub fn change(&mut self, change: Change, from: Value, start: usize) -> Result<Changed, Raised> {
        let task = &self.memory.task;
        let found = match task.finished() {
            Some(note) => (note, task.finished().unwrap_or(Value::EMPTY)),
            None => {
                let mut note = task.started().as_int().unwrap_or(0);
                let mut at = start + task.at();
                let mut is_through = false;
                while !is_through {
                    let bytes = self.source(from);
                    for _ in 0..COUNTED {
                        match change.next(bytes.get(at..).unwrap_or_default()) {
                            ControlFlow::Continue(piece) => {
                                at += piece.used;
                                let is_wide = piece.bytes[0] >= 0x80;
                                note += (piece.size as i32) << SIZE;
                                note |= if piece.is_wrong { IS_WRONG } else { 0 } | if is_wide { IS_WIDE } else { 0 };
                            }
                            ControlFlow::Break(is_wrong) => {
                                note |= if is_wrong { IS_WRONG } else { 0 };
                                is_through = true;
                                break;
                            }
                        }
                    }
                    self.memory.add_work(2 * COUNTED);
                    if !is_through {
                        task.start(Value::int(note));
                        task.go_to(at - start)?;
                    }
                }
                let found = (Value::int(note), Value::int(at as i32));
                task.finish(found.0);
                task.finish(found.1);
                found
            }
        };
        let [note, end] = [found.0, found.1].map(|number| number.as_int().unwrap_or(0));
        let (size, end) = ((note >> SIZE) as usize, end as usize);
        let changed = |value| Changed { value, end, is_wrong: note & IS_WRONG != 0 };
        // What is changed gets longer.
        let is_same =
            matches!(change, Change::Bytes | Change::Quote) && self.text(from).is_some_and(|from| from.len() == size);
        if is_same || size == 0 && change != Change::Encode {
            return Ok(changed(if is_same { from } else { Value::known(Word::Empty) }));
        }
        let block = if change == Change::Encode {
            self.new_buffer(size)?.as_block().unwrap_or_default()
        } else if size == 1 {
            let first = match change.next(self.source(from).get(start..).unwrap_or_default()) {
                ControlFlow::Continue(piece) => piece.bytes[0],
                ControlFlow::Break(_) => 0,
            };
            return Ok(changed(Value::byte(first)));
        } else {
            self.new_letters(if note & IS_WIDE != 0 { Letters::Wide } else { Letters::Ascii }, size)?
        };
        if self.memory.task.finished().is_none() {
            let to = self.memory.span(block).start;
            let mut done = self.memory.task.started().as_int().unwrap_or(0) as usize;
            let mut at = start + self.memory.task.at();
            while at < end {
                let (mut some, mut used) = ([0; COUNTED], 0);
                let bytes = self.source(from).get(..end).unwrap_or_default();
                while let ControlFlow::Continue(piece) = change.next(bytes.get(at..).unwrap_or_default())
                    && let Some(room) = some.get_mut(used..used + piece.size)
                {
                    room.iter_mut().zip(piece.bytes).for_each(|(place, byte)| *place = byte);
                    (at, used) = (at + piece.used, used + piece.size);
                }
                self.memory.write(to + done, some.get(..used).unwrap_or_default());
                done += used;
                self.memory.add_work(2 * COUNTED);
                self.memory.task.start(Value::int(done as i32));
                self.memory.task.go_to(at - start)?;
            }
            self.memory.task.finish(Value::EMPTY);
        }
        Ok(changed(Value::block(block)))
    }

    /// The bytes of a text or of a buffer.
    fn source(&self, value: Value) -> &[u8] {
        self.text(value).unwrap_or_else(|| self.bytes(value))
    }

    /// The same for the library, which says how by a number. Of what is wrong it gets nothing if it says that this counts.
    pub fn change_for(&mut self, from: Value, how: i32) -> Result<Value, Raised> {
        let change = match how >> 1 {
            0 => Change::Units,
            1 => Change::Bytes,
            2 => Change::Decode,
            3 => Change::Encode,
            _ => Change::Quote,
        };
        let from = if self.text(from).is_some() { self.as_letters(from)? } else { from };
        let changed = self.change(change, from, 0)?;
        Ok(if changed.is_wrong && how & 1 != 0 { Value::UNDEFINED } else { changed.value })
    }
}
