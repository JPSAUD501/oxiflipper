// SPDX-License-Identifier: GPL-3.0-only

//! Runs a program on a text. It takes the first way at every fork and writes the other one down, and comes back to that when
//! the first leads nowhere.
//!
//! ```text
//! | how far it came | places | registers, two words each | what was written down, growing up |
//! ```
//!
//! What is written down is a word or two and then a [tag](Tag), and is read from its end. What a way changed is there too, so
//! that going back puts it right again. An expression can have more ways than anyone has time for. Then it runs for as long
//! as the script does, one turn after the other.

use super::cases::{any_same, main_letter};
use super::letters::{Kind, Source, ends_line};
use super::*;
use crate::state::Words;

/// The words that are free before each step. The longest one goes around a loop.
const MARGIN: usize = 8;
/// What it takes to look for the letters that are the same as one outside of ASCII, and how many ranges are looked at in
/// the time of one step.
const SOUGHT: usize = 40;
const RANGES: usize = 8 * RANGE;
/// What a register counts before the first time.
const NEVER: u32 = u32::MAX;

const PHASE_START: usize = 0;
const PHASE_RUN: usize = 1;
/// It goes back to what was written down last.
const PHASE_BACK: usize = 2;
/// It found something, and counts the units up to each place.
const PHASE_UNITS: usize = 3;
const PHASE_FOUND: usize = 4;
const PHASE_NOTHING: usize = 5;

/// What was written down, in the upper bits of its last word. The lower ones are a place in the program, or a number.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Tag {
    /// Another way to go on: the place in the text.
    Fork,
    /// What a place of the match was.
    Place,
    /// What was in a register.
    Register,
    /// A run took so many letters more than it had to, and is at this place.
    Run,
    /// A run took so many letters, and could take another one here.
    LazyRun,
    /// A lazy loop could go around again from this place.
    LazyLoop,
    /// It looks at something without going there, from this place.
    Look,
    /// It did, and what was written down since then up to here is worth nothing, but for what has to be put right.
    Seen,
}

const TAGS: [Tag; 8] =
    [Tag::Fork, Tag::Place, Tag::Register, Tag::Run, Tag::LazyRun, Tag::LazyLoop, Tag::Look, Tag::Seen];
const TAG: u32 = 28;

/// Places in the text are bytes.
#[derive(Default)]
struct State {
    phase: usize,
    /// Where it started, and later on the last place whose unit is known, and that unit.
    byte: usize,
    unit: usize,
    at: usize,
    /// The place in the program.
    pc: usize,
    /// The words that are written down.
    depth: usize,
    /// It goes back to where there were so many, and only puts right what was changed. 0 when it does not.
    floor: usize,
    /// The letters that a run took so far, the bytes that a group and the text have in common, or the places that have
    /// their unit.
    done: usize,
}

struct Matcher<'r> {
    source: Source<'r>,
    program: &'r [u8],
    has_case: bool,
    has_wide_words: bool,
    is_sticky: bool,
    room: &'r mut [u8],
    left: &'r mut u32,
    /// Where the registers are in the room, and what is written down.
    registers: usize,
    base: usize,
    state: State,
}

pub(super) fn run(work: &Work, room: &mut [u8], left: &mut u32) -> Progress {
    let flags = byte_at(work.program, 0);
    let registers = PLACES + 2 * (byte_at(work.program, GROUPS) as usize + 1);
    let mut matcher = Matcher {
        source: Source { bytes: work.text, letters: work.letters, by_letters: flags & BY_LETTERS != 0 },
        program: work.program,
        has_case: flags & IGNORES_CASE == 0,
        has_wide_words: flags & (IGNORES_CASE | BY_LETTERS) == IGNORES_CASE | BY_LETTERS,
        is_sticky: work.flags & IS_STICKY != 0,
        room,
        left,
        registers,
        base: registers + 2 * byte_at(work.program, REGISTERS) as usize,
        state: State::default(),
    };
    matcher.carry(false);
    let progress = loop {
        match matcher.state.phase {
            PHASE_FOUND => break Progress::Found,
            PHASE_NOTHING => break Progress::Nothing,
            _ if !matcher.has_room(MARGIN) => break Progress::Full,
            _ if *matcher.left == 0 => break Progress::Again,
            _ => {}
        }
        matcher.spend(2);
        let has_room = match matcher.state.phase {
            PHASE_START => matcher.start(),
            PHASE_RUN => matcher.step(),
            PHASE_BACK => matcher.go_back(),
            _ => matcher.count_units(),
        };
        if !has_room {
            break Progress::Full;
        }
    };
    matcher.carry(true);
    progress
}

impl Matcher<'_> {
    fn carry(&mut self, is_written: bool) {
        let (words, _) = self.room.as_chunks_mut();
        let mut words = Words::new(words.get_mut(..PLACES).unwrap_or_default(), is_written);
        let state = &mut self.state;
        for size in [
            &mut state.phase,
            &mut state.byte,
            &mut state.unit,
            &mut state.at,
            &mut state.pc,
            &mut state.depth,
            &mut state.floor,
            &mut state.done,
        ] {
            words.size(size);
        }
    }

    fn has_room(&self, words: usize) -> bool {
        (self.base + self.state.depth + words) * WORD <= self.room.len()
    }

    #[inline(never)]
    fn spend(&mut self, work: usize) {
        *self.left = self.left.saturating_sub(work as u32);
    }

    fn push(&mut self, words: &[u32], tag: Tag, rest: usize) {
        for word in words.iter().copied().chain([(tag as u32) << TAG | rest as u32]) {
            set_word(self.room, self.base + self.state.depth, word);
            self.state.depth += 1;
        }
    }

    fn pop(&mut self) -> u32 {
        self.state.depth = self.state.depth.saturating_sub(1);
        word_at(self.room, self.base + self.state.depth)
    }

    fn place(&self, index: usize) -> u32 {
        word_at(self.room, PLACES + index)
    }

    /// The register whose number is in the program: the times that a loop was done, and where it was the last time.
    fn register(&self) -> (usize, [u32; 2]) {
        let index = byte_at(self.program, self.state.pc + 1) as usize;
        (index, [0, 1].map(|word| word_at(self.room, self.registers + 2 * index + word)))
    }

    fn set_register(&mut self, index: usize, words: [u32; 2]) {
        for (word, value) in words.into_iter().enumerate() {
            set_word(self.room, self.registers + 2 * index + word, value);
        }
    }

    fn start(&mut self) -> bool {
        for index in PLACES..self.registers {
            set_word(self.room, index, NOWHERE);
        }
        if self.source.by_letters && self.source.is_middle(self.state.byte) {
            self.state.byte -= 2;
            self.state.unit -= 1;
        }
        set_word(self.room, PLACES, self.state.byte as u32);
        self.go_from(self.state.byte);
        true
    }

    /// Tries the expression at a place.
    fn go_from(&mut self, at: usize) {
        self.go_on(half_at(self.program, CODE) as usize, at);
    }

    fn go_on(&mut self, pc: usize, at: usize) {
        (self.state.phase, self.state.pc, self.state.at) = (PHASE_RUN, pc, at);
    }

    fn fail(&mut self) {
        self.state.phase = PHASE_BACK;
    }

    // Letters.

    /// The bytes of a step.
    fn size(&self, pc: usize) -> usize {
        let op = Op::of(byte_at(self.program, pc));
        1 + op.size() + if op == Op::Set { half_at(self.program, pc + 1) as usize } else { 0 }
    }

    fn main(&mut self, letter: u32) -> u32 {
        if self.has_case {
            return letter;
        }
        self.spend((letter >= 0x80) as usize);
        main_letter(letter, self.source.by_letters)
    }

    /// The place behind the next letter, if that is what a step wants.
    fn take(&mut self, pc: usize) -> Option<usize> {
        let is_backward = byte_at(self.program, pc) & BACKWARD != 0;
        let (letter, next) = self.next(self.state.at, is_backward)?;
        self.has(pc, letter).then_some(next)
    }

    fn next(&self, at: usize, is_backward: bool) -> Option<(u32, usize)> {
        if is_backward { self.source.before(at) } else { self.source.after(at) }
    }

    fn is_word(&self, letter: u32) -> bool {
        Kind::Word.has(letter) || self.has_wide_words && WIDE_WORDS.iter().any(|(wide, _)| *wide as u32 == letter)
    }

    fn has(&mut self, pc: usize, letter: u32) -> bool {
        let operand = byte_at(self.program, pc + 1);
        match Op::of(byte_at(self.program, pc)) {
            Op::Ascii => self.main(letter) == operand as u32,
            Op::Letter => self.main(letter) == letter_in(self.program, pc + 1),
            Op::Dot => !ends_line(letter),
            Op::Class => {
                let is_in = match Kind::from_byte(operand & !NOT) {
                    Kind::Word => self.is_word(letter),
                    kind => kind.has(letter),
                };
                is_in != (operand & NOT != 0)
            }
            Op::Set => {
                let head = pc + 1;
                let ranges = head + SET_HEAD..pc + self.size(pc);
                self.spend(ranges.len() / RANGES);
                let (program, by_letters) = (self.program, self.source.by_letters);
                let has = |letter: u32| match u8::try_from(letter) {
                    Ok(byte @ 0..0x80) => byte_at(program, head + SET_BITS + byte as usize / 8) & 1 << (byte % 8) != 0,
                    _ => program
                        .get(ranges.clone())
                        .unwrap_or_default()
                        .as_chunks::<RANGE>()
                        .0
                        .iter()
                        .any(|range| letter_in(range, 0) <= letter && letter <= letter_in(range, RANGE / 2)),
                };
                let mut is_in = has(letter);
                if !is_in && !self.has_case && letter >= 0x80 {
                    let main = main_letter(letter, by_letters);
                    is_in = has(main) || any_same(main, by_letters, has);
                    self.spend(SOUGHT);
                }
                is_in != (byte_at(program, head + 2) != 0)
            }
            _ => true,
        }
    }

    // Forward.

    fn step(&mut self) -> bool {
        let State { at, pc, .. } = self.state;
        let byte = byte_at(self.program, pc);
        let op = Op::of(byte);
        let after = pc + self.size(pc);
        match op {
            Op::Found => {
                set_word(self.room, PLACES + 1, at as u32);
                (self.state.phase, self.state.done) = (PHASE_UNITS, 0);
            }
            _ if op.is_letter() => match self.take(pc) {
                Some(next) => self.go_on(after, next),
                None => self.fail(),
            },
            Op::Run | Op::LazyRun => self.run(op == Op::LazyRun, after),
            Op::Same => self.compare(byte & BACKWARD != 0, after),
            Op::Keep => {
                self.set_place(byte_at(self.program, pc + 1) as usize, at as u32);
                self.state.pc = after;
            }
            Op::Forget => {
                let [first, last] = [1, 2].map(|index| byte_at(self.program, pc + index) as usize);
                let places = 2 * first..2 * last + 2;
                if !self.has_room(2 * places.len() + MARGIN) {
                    return false;
                }
                self.spend(places.len() / 4);
                for index in places {
                    if self.place(index) != NOWHERE {
                        self.set_place(index, NOWHERE);
                    }
                }
                self.state.pc = after;
            }
            Op::Count => {
                let (index, old) = self.register();
                self.push(&old, Tag::Register, index);
                self.set_register(index, [NEVER, NOWHERE]);
                self.state.pc = target(self.program, pc + 2);
            }
            Op::Loop | Op::LazyLoop => {
                let (_, [count, from]) = self.register();
                let times = count.wrapping_add(1);
                let least = half_at(self.program, pc + 2) as u32;
                let most = half_at(self.program, pc + 4);
                let is_empty = from == at as u32;
                if is_empty && times > least {
                    // Going around without getting anywhere has no end.
                    self.fail();
                } else if times < least {
                    // Without getting anywhere, all but the last time come to the same.
                    self.go_around(if is_empty { least - 1 } else { times });
                } else if most != ALWAYS && times >= most as u32 {
                    self.state.pc = after;
                } else if op == Op::LazyLoop {
                    self.push(&[at as u32], Tag::LazyLoop, pc);
                    self.state.pc = after;
                } else {
                    self.go_around(times);
                    self.push(&[at as u32], Tag::Fork, after);
                }
            }
            Op::Jump => self.state.pc = target(self.program, pc + 1),
            Op::Split => {
                self.push(&[at as u32], Tag::Fork, target(self.program, pc + 1));
                self.state.pc = after;
            }
            Op::Look | Op::LookNot => {
                let (index, old) = self.register();
                self.push(&old, Tag::Register, index);
                self.push(&[at as u32], Tag::Look, pc);
                self.set_register(index, [self.state.depth as u32, NOWHERE]);
                self.state.pc = after;
            }
            Op::Seen | Op::SeenNot => {
                // Before that is the tag of the look, and the place where it started.
                let (_, [depth, _]) = self.register();
                if op == Op::Seen {
                    self.state.at = word_at(self.room, (self.base + depth as usize).saturating_sub(2)) as usize;
                    self.push(&[depth], Tag::Seen, 0);
                    self.state.pc = after;
                } else {
                    self.state.floor = (depth as usize).saturating_sub(2);
                    self.fail();
                }
            }
            _ => {
                let [before, behind] = [true, false].map(|back| self.next(at, back).map(|(letter, _)| letter));
                let is_word = |letter: Option<u32>| letter.is_some_and(|letter| self.is_word(letter));
                let is_so = match op {
                    Op::Start => at == 0,
                    Op::End => behind.is_none(),
                    Op::LineStart => before.is_none_or(ends_line),
                    Op::LineEnd => behind.is_none_or(ends_line),
                    Op::Edge => is_word(before) != is_word(behind),
                    _ => is_word(before) == is_word(behind),
                };
                self.state.pc = after;
                if !is_so {
                    self.fail();
                }
            }
        }
        true
    }

    fn set_place(&mut self, index: usize, place: u32) {
        self.push(&[self.place(index)], Tag::Place, index);
        set_word(self.room, PLACES + index, place);
    }

    /// Does what is in the loop here once more.
    fn go_around(&mut self, times: u32) {
        let (index, old) = self.register();
        self.push(&old, Tag::Register, index);
        self.set_register(index, [times, self.state.at as u32]);
        self.state.pc = target(self.program, self.state.pc + 6);
    }

    /// Takes one letter after the other. A long run takes some turns.
    fn run(&mut self, is_lazy: bool, letter: usize) {
        let [least, most] = [1, 3].map(|index| half_at(self.program, self.state.pc + index));
        let most = match most {
            _ if is_lazy => least as usize,
            ALWAYS => usize::MAX,
            most => most as usize,
        };
        while self.state.done < most
            && let Some(next) = self.take(letter)
        {
            self.state.at = next;
            self.state.done += 1;
            if *self.left == 0 {
                return;
            }
            self.spend(1);
        }
        let done = core::mem::take(&mut self.state.done);
        let Some(more) = done.checked_sub(least as usize) else { return self.fail() };
        let at = self.state.at as u32;
        if is_lazy {
            self.push(&[done as u32, at], Tag::LazyRun, self.state.pc);
        } else if more > 0 {
            self.push(&[more as u32, at], Tag::Run, self.state.pc);
        }
        self.state.pc = letter + self.size(letter);
    }

    /// Whether the text goes on with what a group has.
    fn compare(&mut self, is_backward: bool, after: usize) {
        let group = byte_at(self.program, self.state.pc + 1) as usize;
        let [start, end] = [0, 1].map(|side| self.place(2 * group + side));
        let is_there = start != NOWHERE && end != NOWHERE;
        let (start, end) = (start as usize, end as usize);
        while is_there && start + self.state.done < end {
            let place = if is_backward { end - self.state.done } else { start + self.state.done };
            let (Some(wanted), Some(here)) = (self.next(place, is_backward), self.next(self.state.at, is_backward))
            else {
                break;
            };
            if self.main(wanted.0) != self.main(here.0) {
                break;
            }
            self.state.done += wanted.1.abs_diff(place);
            self.state.at = here.1;
            if *self.left == 0 {
                return;
            }
            self.spend(1);
        }
        let done = core::mem::take(&mut self.state.done);
        if is_there && start + done < end { self.fail() } else { self.state.pc = after }
    }

    // Back.

    fn go_back(&mut self) -> bool {
        if self.state.depth <= self.state.floor {
            self.state.floor = 0;
        }
        if self.state.depth == 0 {
            let start = self.place(0) as usize;
            match self.source.after(start).filter(|_| !self.is_sticky) {
                Some((_, next)) => {
                    set_word(self.room, PLACES, next as u32);
                    self.go_from(next);
                }
                None => self.state.phase = PHASE_NOTHING,
            }
            return true;
        }
        let is_only_put_right = self.state.floor > 0;
        let word = self.pop();
        let rest = (word & ((1 << TAG) - 1)) as usize;
        let tag = TAGS.get((word >> TAG) as usize).copied().unwrap_or(Tag::Fork);
        let last = self.pop();
        match tag {
            Tag::Place => set_word(self.room, PLACES + rest, last),
            Tag::Register => {
                let count = self.pop();
                self.set_register(rest, [count, last]);
            }
            Tag::Run | Tag::LazyRun => {
                let count = self.pop();
                if !is_only_put_right {
                    self.take_back(tag, count, last as usize, rest);
                }
            }
            _ if is_only_put_right => {}
            Tag::Fork => self.go_on(rest, last as usize),
            Tag::LazyLoop => {
                self.go_on(rest, last as usize);
                let (_, [count, _]) = self.register();
                self.go_around(count.wrapping_add(1));
            }
            Tag::Look => {
                if Op::of(byte_at(self.program, rest)) == Op::LookNot {
                    self.go_on(target(self.program, rest + 2), last as usize);
                }
            }
            Tag::Seen => self.state.floor = last as usize,
        }
        true
    }

    /// A run tries it with one letter less, or a lazy one with one more.
    fn take_back(&mut self, tag: Tag, count: u32, at: usize, pc: usize) {
        let letter = pc + 1 + Op::Run.size();
        let after = letter + self.size(letter);
        let most = half_at(self.program, pc + 3);
        self.state.at = at;
        if tag == Tag::Run {
            let is_backward = byte_at(self.program, letter) & BACKWARD != 0;
            let at = self.next(at, !is_backward).map_or(at, |(_, before)| before);
            if count > 1 {
                self.push(&[count - 1, at as u32], tag, pc);
            }
            self.go_on(after, at);
        } else if (most == ALWAYS || count < most as u32)
            && let Some(next) = self.take(letter)
        {
            self.push(&[count + 1, next as u32], tag, pc);
            self.go_on(after, next);
        }
    }

    // What was found.

    /// Gets the next place nearer to its unit. They are near to each other, so it goes from one to the next.
    fn count_units(&mut self) -> bool {
        let index = self.state.done;
        let place = self.place(index);
        let source = Source { by_letters: false, ..self.source };
        let State { byte, unit, .. } = self.state;
        if PLACES + index >= self.registers || source.letters != Letters::Wide {
            self.state.phase = PHASE_FOUND;
        } else if place == NOWHERE {
            self.state.done += 1;
        } else if place as usize == byte {
            set_word(self.room, PLACES + index, unit as u32);
            self.state.done += 1;
        } else if byte > place as usize {
            (self.state.byte, self.state.unit) = (source.before(byte).map_or(0, |(_, byte)| byte), unit - 1);
        } else {
            let end = source.bytes.len();
            (self.state.byte, self.state.unit) = (source.after(byte).map_or(end, |(_, byte)| byte), unit + 1);
        }
        true
    }
}
