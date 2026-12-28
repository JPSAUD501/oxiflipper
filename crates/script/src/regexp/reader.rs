// SPDX-License-Identifier: GPL-3.0-only

//! From the text of an expression to its program. It goes through the text twice: first for the groups and their names,
//! because `\k<name>` and `\1` can stand before what they mean, and then for the code.
//!
//! ```text
//! | how far it came | program ... | free | the brackets that are open, growing down |
//! ```
//!
//! What stands behind a term can change its code: `a|b` and `(ab)*` put a step before what is written already. So the code
//! moves, and every jump in it is the way from there. Behind `(?<=` the terms are turned around, because that is matched from
//! its end to its start.

use super::cases::main_letter;
use super::letters::{Kind, Source};
use super::*;
use crate::fault::Missing;
use crate::state::Words;

/// The words of how far it came.
const HEAD: usize = 14;
const PROGRAM: usize = HEAD * WORD;
/// The bytes that are free before each step. The longest one writes a name.
const MARGIN: usize = 2 + LONGEST_NAME + 64;
const LONGEST_NAME: usize = 128;
/// Every place in a program fits in half a word.
const LONGEST: usize = 0x7e00;
/// Two places for each fit in a byte.
const MOST_GROUPS: usize = 126;
const MOST_OPEN: usize = 256;
/// The bytes of a term that is turned around, with those before it.
const MOST_TURNED: usize = 4096;
/// The bytes of the ranges of a set. All of them are looked at for one letter.
const MOST_RANGES: usize = 1000 * RANGE;
const MOST_DIGITS: usize = 20;
/// The words that an open bracket takes.
const OPEN: usize = 3;
const LAST_LETTER: u32 = 0x10_ffff;

const SYNTAX: Fault = Fault::Syntax;
const TOO_LARGE: Fault = Fault::TooLarge;

const PHASE_CODE: usize = 1;
const PHASE_SET: usize = 2;
const PHASE_DONE: usize = 3;

/// What `*` finds before it.
const NOTHING: usize = 0;
const ONE_LETTER: usize = 1;
const MORE: usize = 2;

/// What a bracket is.
const PLAIN: usize = 0;
const GROUP: usize = 1;
const LOOK: usize = 2;
const LOOK_NOT: usize = 3;

/// How far it came. Every place but `at` is a byte of the room.
#[derive(Default)]
struct State {
    phase: usize,
    /// The place in the text.
    at: usize,
    /// The end of what is written.
    end: usize,
    /// The brackets that are open, and how large the room was then.
    depth: usize,
    size: usize,
    /// Where the last term starts, how many groups stand before it, and what `*` can do with it.
    term: usize,
    before: usize,
    repeats: usize,
    /// Where the part behind the last `|` starts, and the last jump over the parts behind it, or 0.
    part: usize,
    jump: usize,
    groups: usize,
    registers: usize,
    is_backward: bool,
    /// Whether it is between `[` and `]`, while it looks for names.
    is_set: bool,
}

/// One thing between `[` and `]`.
enum Item {
    Letter(u32),
    /// Whether it is everything else.
    Class(Kind, bool),
}

struct Reader<'r> {
    source: Source<'r>,
    flags: u8,
    room: &'r mut [u8],
    left: &'r mut u32,
    state: State,
}

pub(super) fn read(work: &Work, room: &mut [u8], left: &mut u32) -> Progress {
    let mut reader = Reader { source: work.source(), flags: work.flags, room, left, state: State::default() };
    reader.carry(false);
    reader.settle_in();
    let progress = loop {
        let State { phase, at, end, depth, .. } = reader.state;
        if phase == PHASE_DONE {
            break Progress::Read(PROGRAM..end);
        }
        if end > LONGEST {
            break Progress::Wrong(TOO_LARGE);
        }
        if end + MARGIN + depth * OPEN * WORD > reader.room.len() {
            break Progress::Full;
        }
        if *reader.left == 0 {
            break Progress::Again;
        }
        let result = match phase {
            PHASE_CODE => reader.read_term(),
            PHASE_SET => reader.read_item(),
            _ => reader.find_name(),
        };
        reader.spend(2 + reader.state.at.saturating_sub(at) / 4);
        if let Err(fault) = result {
            break Progress::Wrong(fault);
        }
    };
    reader.carry(true);
    progress
}

impl Reader<'_> {
    fn carry(&mut self, is_written: bool) {
        let (words, _) = self.room.as_chunks_mut();
        let mut words = Words::new(words.get_mut(..HEAD).unwrap_or_default(), is_written);
        let state = &mut self.state;
        for size in [
            &mut state.phase,
            &mut state.at,
            &mut state.end,
            &mut state.depth,
            &mut state.size,
            &mut state.term,
            &mut state.before,
            &mut state.repeats,
            &mut state.part,
            &mut state.jump,
            &mut state.groups,
            &mut state.registers,
        ] {
            words.size(size);
        }
        words.is(&mut state.is_backward);
        words.is(&mut state.is_set);
    }

    /// The room can be a larger one than the last time. Then the open brackets go to its end.
    fn settle_in(&mut self) {
        let size = self.room.len();
        let open = self.state.depth * OPEN * WORD;
        if self.state.size != size && open > 0 {
            self.room.copy_within(self.state.size - open..self.state.size, size - open);
        }
        self.state.size = size;
        self.state.end = self.state.end.max(PROGRAM + PROGRAM_HEAD);
    }

    #[inline(never)]
    fn spend(&mut self, work: usize) {
        *self.left = self.left.saturating_sub(work as u32);
    }

    fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    /// Whether `s` and `k` are the same as letters outside of ASCII.
    fn has_wide_words(&self) -> bool {
        self.flags & (IGNORES_CASE | BY_LETTERS) == IGNORES_CASE | BY_LETTERS
    }

    // The text.

    fn next(&self) -> Option<u32> {
        self.source.after(self.state.at).map(|(letter, _)| letter)
    }

    fn take(&mut self) -> Option<u32> {
        let (letter, after) = self.source.after(self.state.at)?;
        self.state.at = after;
        Some(letter)
    }

    fn next_byte(&self) -> u8 {
        byte_at(self.source.bytes, self.state.at)
    }

    fn eat(&mut self, wanted: u8) -> bool {
        let is_there = self.next_byte() == wanted && self.state.at < self.source.bytes.len();
        self.state.at += is_there as usize;
        is_there
    }

    /// So many digits of a base, or none. Without them it takes nothing.
    fn number(&mut self, base: u32, least: usize, most: usize) -> Option<u32> {
        let start = self.state.at;
        let mut number = 0_u32;
        while self.state.at < start + most
            && let Some(digit) = (self.next_byte() as char).to_digit(base)
        {
            number = number.saturating_mul(base).saturating_add(digit);
            self.state.at += 1;
        }
        if self.state.at < start + least {
            self.state.at = start;
            return None;
        }
        Some(number)
    }

    fn decimal(&mut self) -> Result<Option<u32>, Fault> {
        let number = self.number(10, 1, MOST_DIGITS);
        if number.is_some() && self.next_byte().is_ascii_digit() { Err(TOO_LARGE) } else { Ok(number) }
    }

    /// The place of a name and its size. It ends with `>`.
    fn name(&mut self) -> Result<(usize, usize), Fault> {
        let start = self.state.at;
        loop {
            let size = self.state.at - start;
            match self.next_byte() {
                b'>' if size > 0 => break,
                b'0'..=b'9' if size == 0 => return Err(SYNTAX),
                b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'$' | 0x80.. if size < LONGEST_NAME => {}
                b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'$' | 0x80.. => return Err(TOO_LARGE),
                _ => return Err(SYNTAX),
            }
            self.state.at += 1;
        }
        self.state.at += 1;
        Ok((start, self.state.at - 1 - start))
    }

    // What is written.

    fn write_at(&mut self, at: usize, bytes: &[u8]) {
        if let Some(place) = self.room.get_mut(at..at + bytes.len()) {
            place.copy_from_slice(bytes);
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        self.write_at(self.state.end, bytes);
        self.state.end += bytes.len();
    }

    /// Puts bytes before what is at a place.
    fn insert(&mut self, at: usize, bytes: &[u8]) {
        let end = self.state.end;
        self.spend(1 + (end - at) / COPIED);
        if end + bytes.len() <= self.room.len() {
            self.room.copy_within(at..end, at + bytes.len());
        }
        self.write_at(at, bytes);
        self.state.end += bytes.len();
    }

    /// Makes the jump at a place go to another one.
    fn aim(&mut self, at: usize, to: usize) {
        self.write_at(at, &(to as u16).wrapping_sub(at as u16).to_le_bytes());
    }

    fn program(&self) -> &[u8] {
        self.room.get(PROGRAM..self.state.end).unwrap_or_default()
    }

    fn head(&self, index: usize) -> usize {
        byte_at(self.program(), index) as usize
    }

    /// The group with the name at a place of the text.
    fn group_of(&self, (start, size): (usize, usize)) -> Option<u8> {
        let name = self.source.bytes.get(start..start + size)?;
        let program = self.program();
        let mut at = PROGRAM_HEAD;
        for _ in 0..self.head(NAMES) {
            let end = at + 2 + byte_at(program, at + 1) as usize;
            if program.get(at + 2..end) == Some(name) {
                return Some(byte_at(program, at));
            }
            at = end;
        }
        None
    }

    // First, the groups and their names.

    fn find_name(&mut self) -> Result<(), Fault> {
        let Some(letter) = self.take() else {
            let State { end, size, groups, .. } = self.state;
            self.write_at(PROGRAM, &[self.flags, groups as u8]);
            self.write_at(PROGRAM + CODE, &((end - PROGRAM) as u16).to_le_bytes());
            self.state = State { phase: PHASE_CODE, end, size, term: end, part: end, ..State::default() };
            return Ok(());
        };
        match u8::try_from(letter).unwrap_or(0) {
            b'\\' => {
                self.take();
            }
            b'[' => self.state.is_set = true,
            b']' => self.state.is_set = false,
            b'(' if !self.state.is_set => {
                let is_special = self.eat(b'?');
                let has_name = is_special && self.eat(b'<') && !matches!(self.next_byte(), b'=' | b'!');
                if is_special && !has_name {
                    return Ok(());
                }
                self.state.groups += 1;
                if self.state.groups > MOST_GROUPS {
                    return Err(TOO_LARGE);
                }
                if has_name {
                    let name = self.name()?;
                    if self.group_of(name).is_some() {
                        return Err(SYNTAX);
                    }
                    self.spend(3 * self.state.groups);
                    self.write(&[self.state.groups as u8, name.1 as u8]);
                    let bytes = self.source.bytes;
                    self.write(bytes.get(name.0..name.0 + name.1).unwrap_or_default());
                    let names = self.head(NAMES) as u8 + 1;
                    self.write_at(PROGRAM + NAMES, &[names]);
                }
            }
            _ => {}
        }
        Ok(())
    }

    // Then the code.

    fn read_term(&mut self) -> Result<(), Fault> {
        let at = self.state.at;
        let letter = self.take();
        if let Some((least, most)) = self.times(letter)? {
            return self.repeat(least, most);
        }
        self.close_term()?;
        let has = |byte: u8| letter == Some(byte as u32);
        if self.state.jump > 0 && (letter.is_none() || has(b')')) {
            // One in each step, because there can be thousands.
            let jump = self.state.jump;
            let back = half_at(self.room, jump) as usize;
            self.aim(jump, self.state.end);
            self.state.jump = if back > 0 { jump - back } else { 0 };
            self.state.at = at;
            return Ok(());
        }
        let Some(letter) = letter else {
            if self.state.depth > 0 {
                return Err(SYNTAX);
            }
            self.write(&[Op::Found as u8]);
            self.write_at(PROGRAM + REGISTERS, &[self.state.registers as u8]);
            self.state.phase = PHASE_DONE;
            return Ok(());
        };
        let has_lines = self.has(HAS_LINES);
        match u8::try_from(letter).unwrap_or(0) {
            b'|' => {
                let part = self.state.part;
                self.insert(part, &[Op::Split as u8, 0, 0]);
                let jump = self.state.end + 1;
                let back = if self.state.jump > 0 { jump - self.state.jump } else { 0 };
                let [a, b] = (back as u16).to_le_bytes();
                self.write(&[Op::Jump as u8, a, b]);
                let end = self.state.end;
                self.aim(part + 1, end);
                (self.state.jump, self.state.part, self.state.term) = (jump, end, end);
            }
            b'(' => return self.open(),
            b')' => return self.close(),
            b'.' => self.write_letter(if self.has(DOT_IS_ALL) { Op::All } else { Op::Dot }, &[]),
            b'^' => self.write(&[if has_lines { Op::LineStart } else { Op::Start } as u8]),
            b'$' => self.write(&[if has_lines { Op::LineEnd } else { Op::End } as u8]),
            b'[' => {
                let is_not = self.eat(b'^');
                self.write_letter(Op::Set, &[0; SET_HEAD]);
                self.write_at(self.state.term + SET_BITS, &[is_not as u8]);
                self.state.phase = PHASE_SET;
            }
            b'\\' => return self.read_escape(),
            b'{' | b'}' | b']' if self.has(BY_LETTERS) => return Err(SYNTAX),
            _ => self.write_one(letter),
        }
        Ok(())
    }

    /// The last term has all of its code, and the next one starts. Behind `(?<=` it goes before the others.
    fn close_term(&mut self) -> Result<(), Fault> {
        let State { part, term, end, .. } = self.state;
        if self.state.is_backward && term > part && term < end {
            if end - part > MOST_TURNED {
                return Err(TOO_LARGE);
            }
            self.spend((end - part) / 4);
            for piece in [part..term, term..end, part..end] {
                self.room.get_mut(piece).unwrap_or_default().reverse();
            }
        }
        (self.state.term, self.state.before, self.state.repeats) = (end, self.state.groups, NOTHING);
        Ok(())
    }

    fn write_letter(&mut self, op: Op, operand: &[u8]) {
        self.write(&[op as u8 | if self.state.is_backward { BACKWARD } else { 0 }]);
        self.write(operand);
        self.state.repeats = ONE_LETTER;
    }

    fn write_one(&mut self, letter: u32) {
        let letter = if self.has(IGNORES_CASE) { main_letter(letter, self.has(BY_LETTERS)) } else { letter };
        let [a, b, c, _] = letter.to_le_bytes();
        if letter < 0x80 { self.write_letter(Op::Ascii, &[a]) } else { self.write_letter(Op::Letter, &[a, b, c]) }
    }

    /// How often the last term is done at least and at most, if that is what stands here.
    fn times(&mut self, letter: Option<u32>) -> Result<Option<(u32, u32)>, Fault> {
        let all = ALWAYS as u32;
        let times = match letter.and_then(|letter| u8::try_from(letter).ok()) {
            Some(b'*') => (0, all),
            Some(b'+') => (1, all),
            Some(b'?') => (0, 1),
            Some(b'{') => {
                let start = self.state.at;
                let least = self.decimal()?;
                let most = if self.eat(b',') { Some(self.decimal()?.unwrap_or(u32::MAX)) } else { least };
                match (least, most) {
                    (Some(least), Some(most)) if self.eat(b'}') => {
                        if least > most {
                            return Err(SYNTAX);
                        }
                        // No text has as many letters.
                        if least >= all {
                            return Err(TOO_LARGE);
                        }
                        (least, most.min(all))
                    }
                    _ if self.has(BY_LETTERS) => return Err(SYNTAX),
                    _ => {
                        self.state.at = start;
                        return Ok(None);
                    }
                }
            }
            _ => return Ok(None),
        };
        if self.state.repeats == NOTHING { Err(SYNTAX) } else { Ok(Some(times)) }
    }

    fn repeat(&mut self, least: u32, most: u32) -> Result<(), Fault> {
        let is_lazy = self.eat(b'?');
        let term = self.state.term;
        let is_letter = self.state.repeats == ONE_LETTER;
        self.state.repeats = NOTHING;
        let [[a, b], [c, d]] = [least, most].map(|times| (times as u16).to_le_bytes());
        match (least, most) {
            (_, 0) => self.state.end = term,
            (1, 1) => {}
            _ if is_letter => self.insert(term, &[if is_lazy { Op::LazyRun } else { Op::Run } as u8, a, b, c, d]),
            _ => {
                let register = self.register()?;
                let (first, last) = (self.state.before as u8 + 1, self.state.groups as u8);
                let head = [Op::Count as u8, register, 0, 0, Op::Forget as u8, first, last];
                self.insert(term, if last >= first { &head } else { &head[..4] });
                let at = self.state.end;
                self.write(&[if is_lazy { Op::LazyLoop } else { Op::Loop } as u8, register, a, b, c, d, 0, 0]);
                self.aim(term + 2, at);
                self.aim(at + 6, term + 4);
            }
        }
        Ok(())
    }

    fn register(&mut self) -> Result<u8, Fault> {
        let register = self.state.registers as u8;
        self.state.registers += 1;
        if register < u8::MAX { Ok(register) } else { Err(TOO_LARGE) }
    }

    // Brackets.

    fn open(&mut self) -> Result<(), Fault> {
        let State { part, jump, term, before, is_backward, .. } = self.state;
        let mut kind = GROUP;
        if self.eat(b'?') {
            let is_behind = self.eat(b'<');
            kind = match self.take().and_then(|letter| u8::try_from(letter).ok()) {
                Some(b':') if !is_behind => PLAIN,
                Some(b'=') => LOOK,
                Some(b'!') => LOOK_NOT,
                // The name was read before.
                _ if is_behind => {
                    while self.take().is_some_and(|letter| letter != b'>' as u32) {}
                    GROUP
                }
                _ => return Err(SYNTAX),
            };
            if matches!(kind, LOOK | LOOK_NOT) {
                self.state.is_backward = is_behind;
            }
        }
        let number = match kind {
            GROUP => {
                self.state.groups += 1;
                let group = self.state.groups as u8;
                self.write(&[Op::Keep as u8, 2 * group + is_backward as u8]);
                group
            }
            LOOK | LOOK_NOT => {
                let register = self.register()?;
                self.write(&[if kind == LOOK { Op::Look } else { Op::LookNot } as u8, register, 0, 0]);
                register
            }
            _ => 0,
        };
        if self.state.depth == MOST_OPEN {
            return Err(TOO_LARGE);
        }
        self.state.depth += 1;
        let place = self.room.len() / WORD - self.state.depth * OPEN;
        let words =
            [part | jump << 16, term | before << 16, kind | (is_backward as usize) << 8 | (number as usize) << 16];
        for (index, word) in words.into_iter().enumerate() {
            set_word(self.room, place + index, word as u32);
        }
        let end = self.state.end;
        (self.state.part, self.state.jump, self.state.term) = (end, 0, end);
        self.state.before = self.state.groups;
        Ok(())
    }

    fn close(&mut self) -> Result<(), Fault> {
        if self.state.depth == 0 {
            return Err(SYNTAX);
        }
        let place = self.room.len() / WORD - self.state.depth * OPEN;
        let [one, two, three] = [0, 1, 2].map(|index| word_at(self.room, place + index) as usize);
        let (kind, term, number) = (three & 0xff, two & 0xffff, (three >> 16) as u8);
        let is_ahead = !self.state.is_backward;
        self.state.depth -= 1;
        (self.state.part, self.state.jump) = (one & 0xffff, one >> 16);
        (self.state.term, self.state.before) = (term, two >> 16);
        self.state.is_backward = three >> 8 & 1 == 1;
        self.state.repeats = MORE;
        match kind {
            GROUP => self.write(&[Op::Keep as u8, 2 * number + is_ahead as u8]),
            LOOK | LOOK_NOT => {
                self.write(&[if kind == LOOK { Op::Seen } else { Op::SeenNot } as u8, number]);
                self.aim(term + 2, self.state.end);
                // `(?=a)*` is something, for the sake of old pages.
                if !is_ahead || self.has(BY_LETTERS) {
                    self.state.repeats = NOTHING;
                }
            }
            _ => {}
        }
        Ok(())
    }

    // Behind a `\`.

    fn read_escape(&mut self) -> Result<(), Fault> {
        let at = self.state.at;
        let is_strict = self.has(BY_LETTERS);
        let letter = self.take().ok_or(SYNTAX)?;
        if let Some((kind, is_not)) = self.class(letter)? {
            self.write_letter(Op::Class, &[kind as u8 | if is_not { NOT } else { 0 }]);
            return Ok(());
        }
        let group = match u8::try_from(letter).unwrap_or(0) {
            byte @ (b'b' | b'B') => {
                self.write(&[if byte == b'b' { Op::Edge } else { Op::NoEdge } as u8]);
                return Ok(());
            }
            b'k' if is_strict || self.head(NAMES) > 0 => {
                if !self.eat(b'<') {
                    return Err(SYNTAX);
                }
                let name = self.name()?;
                self.spend(3 * self.head(NAMES));
                self.group_of(name).ok_or(SYNTAX)?
            }
            b'1'..=b'9' => {
                self.state.at = at;
                match self.decimal()?.unwrap_or(0) {
                    group if group as usize <= self.head(GROUPS) => group as u8,
                    _ if is_strict => return Err(SYNTAX),
                    _ => 0,
                }
            }
            _ => 0,
        };
        if group > 0 {
            self.write_letter(Op::Same, &[group]);
            self.state.repeats = MORE;
        } else {
            self.state.at = at;
            let letter = self.letter(false)?;
            self.write_one(letter);
        }
        Ok(())
    }

    /// The class that a letter behind `\` stands for, and whether it is everything else.
    fn class(&self, letter: u32) -> Result<Option<(Kind, bool)>, Fault> {
        if self.has(BY_LETTERS) && matches!(letter, 0x50 | 0x70) {
            return Err(Fault::Unsupported(Missing::UnicodeClass));
        }
        Ok(Kind::of(letter).map(|kind| (kind, letter < 0x60)))
    }

    /// The letter that an escape stands for, from behind its `\` on. What means nothing is the letter itself, but for the
    /// flag `u`.
    fn letter(&mut self, is_set: bool) -> Result<u32, Fault> {
        let at = self.state.at;
        let is_strict = self.has(BY_LETTERS);
        let letter = self.take().ok_or(SYNTAX)?;
        let after = self.next_byte();
        let found = match u8::try_from(letter).unwrap_or(0xff) {
            b't' => Some(9),
            b'n' => Some(10),
            b'v' => Some(11),
            b'f' => Some(12),
            b'r' => Some(13),
            b'b' if is_set => Some(8),
            b'0' if !after.is_ascii_digit() => Some(0),
            first @ b'0'..=b'7' if !is_strict => {
                self.state.at = at;
                // Up to 255.
                self.number(8, 1, if first < b'4' { 3 } else { 2 })
            }
            b'c' if after.is_ascii_alphabetic()
                || is_set && !is_strict && (after.is_ascii_digit() || after == b'_') =>
            {
                self.state.at += 1;
                Some(after as u32 & 0x1f)
            }
            b'c' if !is_strict => {
                self.state.at = at;
                Some(b'\\' as u32)
            }
            b'x' => self.number(16, 2, 2),
            b'u' => self.unit()?,
            b'k' if self.head(NAMES) > 0 => None,
            b'-' if is_set => Some(letter),
            byte if b"^$\\.*+?()[]{}|/".contains(&byte) => Some(letter),
            _ => None,
        };
        let is_wrong = is_strict || letter == b'k' as u32 && self.head(NAMES) > 0;
        match found {
            None if is_wrong => Err(SYNTAX),
            found => Ok(found.unwrap_or(letter)),
        }
    }

    /// The letter whose number is behind `\u`.
    fn unit(&mut self) -> Result<Option<u32>, Fault> {
        let is_strict = self.has(BY_LETTERS);
        if is_strict && self.eat(b'{') {
            let letter = self.number(16, 1, MOST_DIGITS).filter(|letter| *letter <= LAST_LETTER).ok_or(SYNTAX)?;
            return if self.eat(b'}') { Ok(Some(letter)) } else { Err(SYNTAX) };
        }
        let first = self.number(16, 4, 4);
        let Some(first @ 0xd800..0xdc00) = first.filter(|_| is_strict) else { return Ok(first) };
        let at = self.state.at;
        if self.eat(b'\\')
            && self.eat(b'u')
            && let Some(second @ 0xdc00..0xe000) = self.number(16, 4, 4)
        {
            return Ok(Some(0x1_0000 + ((first & 0x3ff) << 10) + (second & 0x3ff)));
        }
        self.state.at = at;
        Ok(Some(first))
    }

    // Between `[` and `]`.

    fn read_item(&mut self) -> Result<(), Fault> {
        let set = self.state.term + 1;
        let size = self.state.end - set - SET_HEAD;
        if size > MOST_RANGES {
            return Err(TOO_LARGE);
        }
        if self.eat(b']') {
            self.write_at(set, &(size as u16).to_le_bytes());
            self.state.phase = PHASE_CODE;
            return Ok(());
        }
        let first = self.item()?;
        let at = self.state.at;
        if !self.eat(b'-') || self.next() == Some(b']' as u32) {
            self.state.at = at;
            self.add_item(first);
            return Ok(());
        }
        match (first, self.item()?) {
            (Item::Letter(first), Item::Letter(last)) if first <= last => self.add_range(first, last),
            (Item::Letter(_), Item::Letter(_)) => return Err(SYNTAX),
            _ if self.has(BY_LETTERS) => return Err(SYNTAX),
            (first, last) => [first, Item::Letter(b'-' as u32), last].into_iter().for_each(|item| self.add_item(item)),
        }
        Ok(())
    }

    fn item(&mut self) -> Result<Item, Fault> {
        let letter = self.take().ok_or(SYNTAX)?;
        if letter != b'\\' as u32 {
            return Ok(Item::Letter(letter));
        }
        if let Some((kind, is_not)) = self.class(self.next().ok_or(SYNTAX)?)? {
            self.take();
            return Ok(Item::Class(kind, is_not));
        }
        self.letter(true).map(Item::Letter)
    }

    fn add_item(&mut self, item: Item) {
        match item {
            Item::Letter(letter) => self.add_range(letter, letter),
            Item::Class(kind, false) => {
                kind.ranges().iter().for_each(|range| self.add_range(range.0 as u32, range.1 as u32));
            }
            Item::Class(kind, true) => {
                let has_more = kind == Kind::Word && self.has_wide_words();
                let more: &[(u16, u16)] = if has_more { &WIDE_WORDS } else { &[] };
                let mut first = 0;
                for range in kind.ranges().iter().chain(more) {
                    if range.0 as u32 > first {
                        self.add_range(first, range.0 as u32 - 1);
                    }
                    first = range.1 as u32 + 1;
                }
                self.add_range(first, LAST_LETTER);
            }
        }
    }

    /// When their case does not count, the letters of ASCII are in there in both.
    fn add_range(&mut self, first: u32, last: u32) {
        let low = first..(last + 1).min(0x80);
        self.spend(low.len() / 2);
        for letter in low {
            self.add_ascii(letter as u8);
        }
        if last < 0x80 {
            return;
        }
        let first = first.max(0x80);
        if self.has_wide_words() {
            for (range, letter) in WIDE_WORDS.iter().zip(*b"sk") {
                if (first..=last).contains(&(range.0 as u32)) {
                    self.add_ascii(letter);
                }
            }
        }
        let ([a, b, c, _], [d, e, f, _]) = (first.to_le_bytes(), last.to_le_bytes());
        self.write(&[a, b, c, d, e, f]);
    }

    fn add_ascii(&mut self, letter: u8) {
        let bits = self.state.term + 1 + SET_BITS;
        let both = [letter.to_ascii_lowercase(), letter.to_ascii_uppercase()];
        for letter in if self.has(IGNORES_CASE) { both } else { [letter; 2] } {
            if let Some(place) = self.room.get_mut(bits + letter as usize / 8) {
                *place |= 1 << (letter % 8);
            }
        }
    }
}
