// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    buzzer::Buzzer,
    instruction::{Half, Index, Instruction, Kept, Operation, Part, Place, Value, When},
    rom::Rom,
    state::{CARRY, DECIMAL, DISPLAY, OPEN, Source, State, ZERO},
};

/// Cycles from the end of an instruction to the first one of an interrupt.
const CALL: u32 = 12;

/// The chip without its program, which goes in with each [`Chip::step`].
pub struct Chip {
    pub(crate) state: State,
    pub(crate) display: [u8; DISPLAY],
    /// K00 to K03, one to a bit.
    pub(crate) keys: u8,
    pub(crate) buzzer: Buzzer,
    /// Whether interrupts were let in before the last instruction. One that lets them in only counts after the next:
    /// so an interrupt is left, by EI and RET, before another one comes.
    was_open: bool,
    /// It waits for an interrupt.
    is_halted: bool,
}

/// Why the program cannot go on. Nothing but a new start gets it out of there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// It went to a place where there is no program.
    Outside,
    /// It waits for an interrupt, and lets none in.
    Asleep,
}

impl Chip {
    /// As the power comes on, with this at the inputs K00 to K03.
    pub const fn new(keys: u8) -> Self {
        Self {
            state: State::START,
            display: [0; DISPLAY],
            keys,
            buzzer: Buzzer::new(),
            was_open: false,
            is_halted: false,
        }
    }

    /// Goes on from a state. What was on the display is not a part of it, so give that to [`Chip::set_display`].
    pub fn resume(&mut self, state: State) {
        self.state = state;
        self.state.fit();
        self.mend_times();
        self.buzzer = Buzzer::new();
        self.buzzer.restart(self.state.cycles);
        (self.was_open, self.is_halted) = (self.has(OPEN), false);
    }

    pub const fn state(&self) -> &State {
        &self.state
    }

    /// The digits of the display's memory, one to a byte.
    pub const fn display(&self) -> &[u8; DISPLAY] {
        &self.display
    }

    pub fn set_display(&mut self, display: &[u8; DISPLAY]) {
        self.display = display.map(|digit| digit & 0xF);
    }

    /// Lets an interrupt in, or does the next instruction, and says how many cycles that took.
    pub fn step(&mut self, rom: &Rom) -> Result<u32, Stop> {
        let cycles = if let Some(source) = self.called() {
            self.let_in(source);
            CALL
        } else {
            let known = rom.word(self.state.counter).and_then(Instruction::decode);
            let instruction = known.ok_or(Stop::Outside)?;
            self.was_open = self.has(OPEN);
            self.run(instruction)?;
            instruction.cycles()
        };
        self.pass(cycles);
        Ok(cycles)
    }

    /// Who the program is called for now. Between PSET and its jump nobody is: the page of the jump would be lost.
    fn called(&self) -> Option<Source> {
        let is_open = self.was_open && self.has(OPEN) && self.state.next_page == page(self.state.counter);
        Source::ALL.into_iter().find(|source| is_open && self.state.is_pending(*source))
    }

    fn let_in(&mut self, source: Source) {
        // After it the program goes on behind the one that waited.
        if core::mem::take(&mut self.is_halted) {
            self.state.counter = after(self.state.counter);
        }
        self.push_counter(self.state.counter);
        self.state.flags &= !OPEN;
        self.was_open = false;
        self.go(self.state.counter & 0x1000 | 0x100 | source.vector());
    }

    fn run(&mut self, instruction: Instruction) -> Result<(), Stop> {
        let next = after(self.state.counter);
        let there = u16::from(self.state.next_page) << 8;
        // In the bank that the program is in. Only a jump goes to another one.
        let here = |page: u8| next & 0x1000 | u16::from(page & 0xF) << 8;
        let mut to = next;
        match instruction {
            Instruction::Page(page) => {
                (self.state.counter, self.state.next_page) = (next, page);
                return Ok(());
            }
            Instruction::Jump(when, step) => {
                let is_met = match when {
                    When::Always => true,
                    When::Carry => self.has(CARRY),
                    When::NoCarry => !self.has(CARRY),
                    When::Zero => self.has(ZERO),
                    When::NotZero => !self.has(ZERO),
                };
                to = if is_met { there | u16::from(step) } else { next };
            }
            Instruction::JumpToBa => to = there | u16::from(self.state.b << 4 | self.state.a),
            Instruction::Call(step) => {
                self.push_counter(next);
                to = here(self.state.next_page) | u16::from(step);
            }
            Instruction::CallZero(step) => {
                self.push_counter(next);
                to = here(0) | u16::from(step);
            }
            Instruction::Return => to = self.pop_counter(),
            Instruction::ReturnAndSkip => to = after(self.pop_counter()),
            Instruction::ReturnWith(pair) => {
                to = self.pop_counter();
                self.store_pair(pair);
            }
            Instruction::Halt => {
                if !self.has(OPEN) {
                    return Err(Stop::Asleep);
                }
                self.is_halted = true;
                to = self.state.counter;
            }
            Instruction::Nothing(_) => {}
            Instruction::LoadIndex(index, pair) => {
                let index = self.index(index);
                *index = *index & 0xF00 | u16::from(pair);
            }
            Instruction::StorePair(pair) => self.store_pair(pair),
            Instruction::AddToPart(part, value) => {
                let (sum, carry) = add(self.part(part), value, self.has(CARRY), false);
                self.set_part(part, sum);
                self.set_results(sum, carry);
            }
            Instruction::ComparePart(part, value) => {
                let (rest, borrow) = subtract(self.part(part), value, false, false);
                self.set_results(rest, borrow);
            }
            Instruction::LoadPart(part, place) => {
                let value = self.get(place);
                self.set_part(part, value);
            }
            Instruction::ReadPart(place, part) => self.put(place, self.part(part)),
            Instruction::Load(place, value, index) => {
                let value = self.value(value);
                self.put(place, value);
                if let Some(index) = index {
                    self.go_on(index, 1);
                }
            }
            Instruction::Combine(operation, place, value) => self.combine(operation, place, value),
            Instruction::Compare(place, value) => {
                let (one, other) = (self.get(place), self.value(value));
                let (rest, borrow) = subtract(one, other, false, false);
                self.set_results(rest, borrow);
            }
            Instruction::Test(place, value) => {
                let common = self.get(place) & self.value(value);
                self.set(ZERO, common == 0);
            }
            Instruction::RotateLeft(place) => {
                let value = self.get(place);
                let carry = u8::from(self.has(CARRY));
                self.put(place, value << 1 & 0xF | carry);
                self.set(CARRY, value & 8 != 0);
            }
            Instruction::RotateRight(place) => {
                let value = self.get(place);
                let carry = u8::from(self.has(CARRY));
                self.put(place, value >> 1 | carry << 3);
                self.set(CARRY, value & 1 != 0);
            }
            Instruction::AddAndStep(index, place) => {
                self.combine(Operation::AddWithCarry, at(index), Value::Of(place));
                self.go_on(index, 1);
            }
            Instruction::SubtractAndStep(index, place) => {
                self.combine(Operation::SubtractWithCarry, at(index), Value::Of(place));
                self.go_on(index, 1);
            }
            Instruction::SetFlags(flags) => self.state.flags |= flags,
            Instruction::KeepFlags(flags) => self.state.flags &= flags,
            Instruction::Increment(at) => {
                let (sum, carry) = add(self.read(u16::from(at)), 1, false, false);
                self.write(u16::from(at), sum);
                self.set_results(sum, carry);
            }
            Instruction::Decrement(at) => {
                let (rest, borrow) = subtract(self.read(u16::from(at)), 1, false, false);
                self.write(u16::from(at), rest);
                self.set_results(rest, borrow);
            }
            Instruction::Store(at, place) => {
                let value = self.get(place);
                self.write(u16::from(at), value);
            }
            Instruction::Fetch(place, at) => {
                let value = self.read(u16::from(at));
                self.put(place, value);
            }
            Instruction::Push(kept) => {
                let value = match kept {
                    Kept::Of(place) => self.get(place),
                    Kept::Part(part) => self.part(part),
                    Kept::Flags => self.state.flags,
                };
                self.push(value);
            }
            Instruction::Pop(kept) => {
                let value = self.pop();
                match kept {
                    Kept::Of(place) => self.put(place, value),
                    Kept::Part(part) => self.set_part(part, value),
                    Kept::Flags => self.state.flags = value,
                }
            }
            Instruction::StackDown => self.state.stack = self.state.stack.wrapping_sub(1),
            Instruction::StackUp => self.state.stack = self.state.stack.wrapping_add(1),
            Instruction::LoadStack(half, place) => {
                let value = self.get(place);
                self.state.stack = match half {
                    Half::High => self.state.stack & 0xF | value << 4,
                    Half::Low => self.state.stack & 0xF0 | value,
                };
            }
            Instruction::ReadStack(place, half) => {
                let value = match half {
                    Half::High => self.state.stack >> 4,
                    Half::Low => self.state.stack & 0xF,
                };
                self.put(place, value);
            }
        }
        self.go(to);
        Ok(())
    }

    /// The next jump is in the same page again, unless PSET says something else.
    const fn go(&mut self, to: u16) {
        (self.state.counter, self.state.next_page) = (to, page(to));
    }

    fn combine(&mut self, operation: Operation, place: Place, value: Value) {
        let (one, other) = (self.get(place), self.value(value));
        let (carry, is_decimal) = (self.has(CARRY), self.has(DECIMAL));
        let (result, carry) = match operation {
            Operation::Add => add(one, other, false, is_decimal),
            Operation::AddWithCarry => add(one, other, carry, is_decimal),
            Operation::Subtract => subtract(one, other, false, is_decimal),
            Operation::SubtractWithCarry => subtract(one, other, carry, is_decimal),
            Operation::And => (one & other, carry),
            Operation::Or => (one | other, carry),
            Operation::Xor => (one ^ other, carry),
        };
        self.put(place, result);
        self.set_results(result, carry);
    }

    const fn has(&self, flag: u8) -> bool {
        self.state.flags & flag != 0
    }

    const fn set(&mut self, flag: u8, is_set: bool) {
        self.state.flags = self.state.flags & !flag | if is_set { flag } else { 0 };
    }

    const fn set_results(&mut self, result: u8, carry: bool) {
        self.set(ZERO, result == 0);
        self.set(CARRY, carry);
    }

    fn get(&mut self, place: Place) -> u8 {
        match place {
            Place::A => self.state.a,
            Place::B => self.state.b,
            Place::AtX => self.read(self.state.x),
            Place::AtY => self.read(self.state.y),
        }
    }

    fn put(&mut self, place: Place, value: u8) {
        match place {
            Place::A => self.state.a = value,
            Place::B => self.state.b = value,
            Place::AtX => self.write(self.state.x, value),
            Place::AtY => self.write(self.state.y, value),
        }
    }

    fn value(&mut self, value: Value) -> u8 {
        match value {
            Value::Of(place) => self.get(place),
            Value::Is(number) => number,
        }
    }

    const fn index(&mut self, index: Index) -> &mut u16 {
        match index {
            Index::X => &mut self.state.x,
            Index::Y => &mut self.state.y,
        }
    }

    /// The highest digit of an index stays as it is.
    const fn go_on(&mut self, index: Index, by: u16) {
        let index = self.index(index);
        *index = *index & 0xF00 | (*index + by) & 0xFF;
    }

    const fn part(&self, part: Part) -> u8 {
        let index = match part.index {
            Index::X => self.state.x,
            Index::Y => self.state.y,
        };
        (index >> part.shift) as u8 & 0xF
    }

    const fn set_part(&mut self, part: Part, value: u8) {
        let index = self.index(part.index);
        *index = *index & !(0xF << part.shift) | (value as u16) << part.shift;
    }

    fn store_pair(&mut self, pair: u8) {
        for digit in [pair & 0xF, pair >> 4] {
            self.write(self.state.x, digit);
            self.go_on(Index::X, 1);
        }
    }

    fn push(&mut self, value: u8) {
        self.state.stack = self.state.stack.wrapping_sub(1);
        self.write(u16::from(self.state.stack), value);
    }

    fn pop(&mut self) -> u8 {
        let value = self.read(u16::from(self.state.stack));
        self.state.stack = self.state.stack.wrapping_add(1);
        value
    }

    /// The bank does not go with it.
    fn push_counter(&mut self, counter: u16) {
        for shift in [8, 4, 0] {
            self.push((counter >> shift) as u8 & 0xF);
        }
    }

    fn pop_counter(&mut self) -> u16 {
        [0, 4, 8]
            .into_iter()
            .fold(self.state.counter & 0x1000, |counter, shift| counter | u16::from(self.pop()) << shift)
    }

    /// Where there is nothing it reads as 0.
    fn read(&mut self, at: u16) -> u8 {
        match at {
            0xF00..=0xF7F => self.read_register(at as u8),
            _ => self.digit(at).map_or(0, |digit| *digit),
        }
    }

    fn write(&mut self, at: u16, value: u8) {
        match at {
            0xF00..=0xF7F => self.write_register(at as u8, value),
            _ => {
                if let Some(digit) = self.digit(at) {
                    *digit = value;
                }
            }
        }
    }

    fn digit(&mut self, at: u16) -> Option<&mut u8> {
        match at {
            0xE00..=0xE4F => self.display.get_mut(usize::from(at - 0xE00)),
            0xE80..=0xECF => self.display.get_mut(usize::from(at - 0xE80) + DISPLAY / 2),
            _ => self.state.memory.get_mut(usize::from(at)),
        }
    }
}

const fn at(index: Index) -> Place {
    match index {
        Index::X => Place::AtX,
        Index::Y => Place::AtY,
    }
}

const fn page(counter: u16) -> u8 {
    (counter >> 8) as u8
}

/// The counter goes round in its bank.
const fn after(counter: u16) -> u16 {
    counter & 0x1000 | (counter + 1) & 0xFFF
}

/// The digit, and whether there is one to carry: table 2.3.1.1, for numbers over 9 too.
const fn add(one: u8, other: u8, carry: bool, is_decimal: bool) -> (u8, bool) {
    let sum = one + other + carry as u8;
    if is_decimal && sum >= 10 { ((sum - 10) & 0xF, true) } else { (sum & 0xF, sum > 0xF) }
}

const fn subtract(one: u8, other: u8, borrow: bool, is_decimal: bool) -> (u8, bool) {
    let (rest, is_under) = one.overflowing_sub(other + borrow as u8);
    let rest = if is_decimal && is_under { rest.wrapping_sub(6) } else { rest };
    (rest & 0xF, is_under)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table 2.3.1.1 of the manual.
    #[test]
    fn digits_are_counted_as_in_the_table() {
        let sums =
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5];
        for (sum, decimal) in (0..).zip(sums) {
            let (one, carry) = (sum.min(15), sum == 31);
            let other = sum - one - u8::from(carry);
            assert_eq!(add(one, other, carry, true), (decimal, sum >= 10), "{sum}");
            assert_eq!(add(one, other, carry, false), (sum % 16, sum >= 16), "{sum}");
        }
        let rests = [10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        for (missing, decimal) in (1..=16).rev().zip(rests) {
            let (other, borrow) = (u8::min(missing, 15), missing == 16);
            assert_eq!(subtract(0, other, borrow, true), (decimal, true), "-{missing}");
            assert_eq!(subtract(0, other, borrow, false), (16 - missing, true), "-{missing}");
            assert_eq!(subtract(15, other, borrow, true).1, borrow);
        }
    }
}
