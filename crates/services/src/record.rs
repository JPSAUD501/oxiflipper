// SPDX-License-Identifier: GPL-3.0-only

//! What is kept when the firmware stops by mistake, and told after the start. It lies in memory that a restart does not
//! touch, as plain numbers and letters, because what is there after the power was gone can be anything. It stays there, through more
//! restarts, until a file has it.

use core::ops::Range;

use crate::{
    Text, Writes,
    calendar::{Stamp, at, seconds},
};

/// How many callers it has, at most.
pub const DEPTH: usize = 16;

/// How long a record is, in bytes. All of it is numbers of four bytes, with the lowest one first, and texts.
pub const SIZE: usize = 384;

/// The first bytes. The emulator's script looks for them to see that a firmware crashed.
const MARK: &[u8; 12] = b"oxi crash 1\0";
/// What became of it.
const STATE: usize = 12;
/// The sum of all that follows.
const SUM: usize = 16;
/// Four numbers.
const CAUSE: usize = 20;
const UPTIME: usize = 36;
const STACK_LEFT: usize = 40;
const REGISTERS: usize = 44;
const TRAIL: usize = 112;
const VERSION: Place = Place { length: 176, start: 188, room: 16 };
const PLACE: Place = Place { length: 180, start: 204, room: 48 };
const MESSAGE: Place = Place { length: 184, start: 252, room: 96 };
// These came later, and a record of an older version has zeros there.
const MEMORY_LEFT: usize = 348;
const RADIO_CORE: usize = 352;
const DOING: Place = Place { length: 356, start: 360, room: 20 };
const BUILD: usize = 380;
const _: () = assert!(BUILD + 4 == SIZE);

/// Where the length of a text is, and the text.
#[derive(Clone, Copy)]
struct Place {
    length: usize,
    start: usize,
    room: usize,
}

/// What became of a record. A number that is neither of these is the date of the start that told it.
const NEW: u32 = 0;
const WRITTEN: u32 = 1;

/// How much lies between the stack and the rest of the memory, and may not be touched. A call that takes more than this at
/// once can still jump over it.
pub const GUARD: u32 = 1024;

/// Where that is, when the rest ends at this address. The memory protection wants a multiple of its size as its start.
pub const fn guard(end: u32) -> Range<u32> {
    let start = end.next_multiple_of(GUARD);
    start..start + GUARD
}

/// Why it stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// The firmware found that something is not as it has to be.
    Panic,
    /// The stack ran into what lies below it.
    Stack,
    /// A task did not end its turn.
    Hang,
    /// The core could not go on.
    Fault(Fault),
    /// Nobody handles this interrupt.
    Interrupt(u16),
}

/// What the core could not do, with the address where it could not, when it knows that.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fault {
    /// The register in which it says why, `CFSR`.
    pub status: u32,
    pub address: Option<u32>,
}

/// What the core was doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Registers {
    /// R0 to R12.
    pub general: [u32; 13],
    pub stack: u32,
    pub caller: u32,
    pub at: u32,
    pub status: u32,
}

/// The second core, which has the radio of Bluetooth.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RadioCore {
    #[default]
    Off,
    Running,
    /// It stopped by a mistake of its own, at this address.
    Stopped(u32),
}

/// Everything that a developer needs, and from which a screen can say in a sentence what happened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Facts<'f> {
    pub cause: Cause,
    /// How long the device was on, in seconds.
    pub uptime: u32,
    /// The least of the stack that was ever free, in bytes.
    pub stack_left: u32,
    pub registers: Registers,
    /// Who called whom, from the last one, and zeros after the first. Some of them may be left over from calls that had
    /// ended. What is below the flash is counted from the start of the part that `place` names.
    pub trail: [u32; DEPTH],
    pub version: &'f str,
    /// Which build of that version it was. Zero when nobody said it, as older versions do not.
    pub build: u32,
    /// Where it was: an address, and the part from the card that it is in, or that called what is there. `cargo crash` finds
    /// the file and the line. Older versions wrote those here.
    pub place: &'f str,
    /// What there is to say in words. Older versions have the one of the panic here.
    pub message: &'f str,
    /// The screen or the work that was on. Nothing when nobody said it.
    pub doing: &'f str,
    /// What was free of the memory that comes and goes, in bytes, when somebody said it.
    pub memory_left: Option<u32>,
    pub radio_core: RadioCore,
}

/// It as it lies in the memory, where any bits can be. Whoever wants to know something reads it from there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(transparent)]
pub struct Record([u8; SIZE]);

/// What the device did last before this start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Last {
    /// It was off, or had no power at all.
    Off,
    /// The person or a program asked for a restart.
    Restart,
    /// Left and Back, or a probe.
    Reset,
    /// It crashed. The record says how.
    Crash,
    /// Nothing ran any more, not even what notices that, so there is no record.
    Hang,
}

impl Last {
    /// From `RCC_CSR`, whose highest bits say what restarted the chip, and stay until they are cleared.
    pub const fn from_flags(flags: u32, has_record: bool) -> Self {
        const POWER: u32 = 1 << 27;
        const SOFTWARE: u32 = 1 << 28;
        const WATCHDOG: u32 = 1 << 29;
        match flags {
            // The memory does not outlive this, whatever it seems to say.
            _ if flags & POWER != 0 => Self::Off,
            _ if has_record => Self::Crash,
            _ if flags & WATCHDOG != 0 => Self::Hang,
            _ if flags & SOFTWARE != 0 => Self::Restart,
            _ => Self::Reset,
        }
    }
}

impl Fault {
    /// Whether there was no room to put the registers on the stack.
    const fn is_stacking(self) -> bool {
        self.status & (1 << 4 | 1 << 12) != 0
    }

    /// The names of the bits are those of the ARMv7-M manual, B3.2.15.
    const fn name(self) -> &'static str {
        match self.status {
            s if s & 0xffff_0000 != 0 => match s >> 16 {
                u if u & 1 << 9 != 0 => "divided by zero",
                u if u & 1 << 8 != 0 => "unaligned access",
                u if u & 1 << 3 != 0 => "no coprocessor",
                u if u & 1 << 2 != 0 => "bad return from an interrupt",
                u if u & 1 << 1 != 0 => "bad state, such as a jump to an even address",
                _ => "no such instruction",
            },
            s if s & 0xff00 != 0 => match self.address {
                Some(_) => "nothing at that address",
                None => "nothing at an address that was written before",
            },
            s if s & 0x1 != 0 => "ran what is no code",
            s if s & 0xff != 0 => match self.address {
                Some(NULL..FLASH) => "went through a null pointer",
                _ => "touched forbidden memory",
            },
            _ => "hard fault",
        }
    }
}

const NULL: u32 = 0;
/// Where the flash starts. What is below it is the null pointer and what lies near it.
const FLASH: u32 = 0x0800_0000;

impl Cause {
    /// Sorts out what the core says. `guard` is what lies below the stack, which nobody may touch.
    pub fn of_fault(fault: Fault, stack: u32, guard: core::ops::Range<u32>) -> Self {
        let is_in_guard = fault.address.is_some_and(|address| guard.contains(&address));
        if is_in_guard || fault.is_stacking() && stack < guard.end { Self::Stack } else { Self::Fault(fault) }
    }

    const fn numbers(self) -> [u32; 4] {
        match self {
            Self::Panic => [1, 0, 0, 0],
            Self::Stack => [2, 0, 0, 0],
            Self::Hang => [3, 0, 0, 0],
            Self::Fault(Fault { status, address: Some(address) }) => [4, status, 1, address],
            Self::Fault(Fault { status, address: None }) => [4, status, 0, 0],
            Self::Interrupt(number) => [5, number as u32, 0, 0],
        }
    }

    const fn of_numbers(numbers: [u32; 4]) -> Option<Self> {
        Some(match numbers {
            [1, ..] => Self::Panic,
            [2, ..] => Self::Stack,
            [3, ..] => Self::Hang,
            [4, status, 0, _] => Self::Fault(Fault { status, address: None }),
            [4, status, _, address] => Self::Fault(Fault { status, address: Some(address) }),
            [5, number, ..] => Self::Interrupt(number as u16),
            _ => return None,
        })
    }

    pub fn say(self, to: &mut Writes<'_>) {
        to.text(match self {
            Self::Panic => "panic",
            Self::Stack => "the stack ran over",
            Self::Hang => "a task hung",
            Self::Fault(fault) => fault.name(),
            Self::Interrupt(_) => "nobody handles interrupt ",
        });
        match self {
            Self::Panic | Self::Stack | Self::Hang => {}
            Self::Fault(Fault { status, address }) => {
                to.text(", status 0x").hex(status);
                if let Some(address) = address {
                    to.text(", address 0x").hex(address);
                }
            }
            Self::Interrupt(number) => _ = to.number(number.into()),
        }
    }
}

impl RadioCore {
    pub fn say(self, to: &mut Writes<'_>) {
        match self {
            Self::Off => _ = to.text("off"),
            Self::Running => _ = to.text("running"),
            Self::Stopped(at) => _ = to.text("stopped by itself at 0x").hex(at),
        }
    }
}

impl Record {
    /// Any bits, which are no record.
    pub const EMPTY: Self = Self([0; SIZE]);

    pub fn write(&mut self, facts: &Facts<'_>) {
        let Registers { general, stack, caller, at, status } = &facts.registers;
        *self = Self::EMPTY;
        self.put(CAUSE, &facts.cause.numbers());
        self.put(UPTIME, &[facts.uptime, facts.stack_left]);
        self.put(REGISTERS, general);
        self.put(REGISTERS + 4 * general.len(), &[*stack, *caller, *at, *status]);
        self.put(TRAIL, &facts.trail);
        let texts = [(VERSION, facts.version), (PLACE, facts.place), (MESSAGE, facts.message), (DOING, facts.doing)];
        for (place, text) in texts {
            self.put_text(place, text);
        }
        let radio_core = match facts.radio_core {
            RadioCore::Off => 0,
            RadioCore::Running => 1,
            RadioCore::Stopped(at) => at.max(2),
        };
        self.put(MEMORY_LEFT, &[facts.memory_left.map_or(0, |left| left.saturating_add(1)), radio_core]);
        self.put(BUILD, &[facts.build]);
        self.put(SUM, &[self.sum()]);
        self.0[..STATE].copy_from_slice(MARK);
    }

    /// Nothing noticed that nothing ran any more, until the watchdog of the chip did. So there is only this to say.
    pub fn write_silent_hang(&mut self, version: &str) {
        self.write(&Facts {
            cause: Cause::Hang,
            uptime: 0,
            stack_left: 0,
            registers: Registers::default(),
            trail: [0; DEPTH],
            version,
            build: 0,
            place: "",
            message: "nothing ran any more, so nothing else could be kept",
            doing: "",
            memory_left: None,
            radio_core: RadioCore::Off,
        });
    }

    /// The start that found it new told it, at this moment.
    pub fn is_told(&mut self, now: Stamp) {
        if self.number(STATE) == NEW {
            self.put(STATE, &[seconds(now).unwrap_or_default().max(WRITTEN + 1)]);
        }
    }

    /// A file has it, and it is not needed here any more.
    pub fn is_written(&mut self) {
        self.put(STATE, &[WRITTEN]);
    }

    /// Whether this is a record, and no file has it.
    pub fn is_there(&self) -> bool {
        self.0.starts_with(MARK)
            && self.number(STATE) != WRITTEN
            && self.number(SUM) == self.sum()
            && Cause::of_numbers(self.numbers(CAUSE)).is_some()
    }

    /// Whether it is there, and no start told it.
    pub fn is_new(&self) -> bool {
        self.is_there() && self.number(STATE) == NEW
    }

    /// The date of the start that told it, a moment after it was made. None when this start is the first after it.
    pub fn told(&self) -> Option<Stamp> {
        let state = self.number(STATE);
        (state != NEW).then(|| at(state))
    }

    /// It is a panic where it is no record.
    pub fn cause(&self) -> Cause {
        Cause::of_numbers(self.numbers(CAUSE)).unwrap_or(Cause::Panic)
    }

    pub fn uptime(&self) -> u32 {
        self.number(UPTIME)
    }

    pub fn stack_left(&self) -> u32 {
        self.number(STACK_LEFT)
    }

    /// R0 to R12, the stack, who called, where it was, and the status.
    pub fn registers(&self) -> [u32; 17] {
        self.numbers(REGISTERS)
    }

    pub fn at(&self) -> u32 {
        self.number(REGISTERS + 4 * 15)
    }

    /// Who called whom, and how many of them there are.
    pub fn callers(&self) -> ([u32; DEPTH], usize) {
        let all = self.numbers(TRAIL);
        (all, all.iter().take_while(|caller| **caller != 0).count())
    }

    pub fn place(&self) -> &str {
        self.text(PLACE)
    }

    pub fn message(&self) -> &str {
        self.text(MESSAGE)
    }

    pub fn doing(&self) -> &str {
        self.text(DOING)
    }

    pub fn memory_left(&self) -> Option<u32> {
        self.number(MEMORY_LEFT).checked_sub(1)
    }

    pub fn radio_core(&self) -> RadioCore {
        match self.number(RADIO_CORE) {
            0 => RadioCore::Off,
            1 => RadioCore::Running,
            at => RadioCore::Stopped(at),
        }
    }

    /// Whether it is a [silent hang](Self::write_silent_hang), where no number means anything.
    pub fn is_silent(&self) -> bool {
        self.cause() == Cause::Hang && self.registers() == [0; 17]
    }

    /// The version and the build, for whoever looks for what was on the device.
    pub fn say_firmware(&self, to: &mut Writes<'_>) {
        to.text(self.text(VERSION));
        match self.number(BUILD) {
            0 => {}
            build => _ = to.text(", build ").hex(build),
        }
    }

    /// Gives what a developer reads, line by line.
    pub fn tell(&self, give: &mut dyn FnMut(&str)) {
        let mut line = Text::<{ crate::log::LONGEST }>::EMPTY;
        let mut ends = |line: &mut Text<_>| {
            give(line.as_str());
            *line = Text::EMPTY;
        };
        let mut to = line.writes();
        self.cause().say(&mut to);
        to.text(", after ").number(self.uptime()).text(" s in ");
        self.say_firmware(&mut to);
        to.text(", with ").number(self.stack_left()).text(" bytes of the stack never used");
        ends(&mut line);
        let (message, place) = (self.message(), self.place());
        if !message.is_empty() || !place.is_empty() {
            let at = match (message, place) {
                (_, "") => "",
                ("", _) => "at ",
                _ => ", at ",
            };
            line.writes().text(message).text(at).text(place);
            ends(&mut line);
        }
        let registers = self.registers();
        let (general, [stack, caller, at, status]) = registers.split_last_chunk().unwrap_or((&[], &[0; 4]));
        // A panic is an ordinary call.
        if self.cause() != Cause::Panic {
            let mut to = line.writes();
            to.text("at ").hex(*at).text(" called from ").hex(*caller);
            to.text(", stack ").hex(*stack).text(", status ").hex(*status);
            ends(&mut line);
            line.writes().text("r0 to r12:").all_hex(general);
            ends(&mut line);
        }
        let (callers, count) = self.callers();
        if count > 0 {
            line.writes().text("callers:").all_hex(&callers[..count]);
            ends(&mut line);
        }
        if self.is_silent() {
            return;
        }
        let mut to = line.writes();
        to.text("the radio core: ");
        self.radio_core().say(&mut to);
        if let Some(left) = self.memory_left() {
            to.text(", ").number(left).text(" bytes of memory free");
        }
        if !self.doing().is_empty() {
            to.text(", during ").text(self.doing());
        }
        ends(&mut line);
    }

    #[inline(never)]
    fn put(&mut self, from: usize, numbers: &[u32]) {
        let to = self.0.get_mut(from..).unwrap_or_default();
        to.as_chunks_mut().0.iter_mut().zip(numbers).for_each(|(to, number)| *to = number.to_le_bytes());
    }

    fn put_text(&mut self, Place { length, start, room }: Place, text: &str) {
        let text = &text[..text.floor_char_boundary(room)];
        self.put(length, &[text.len() as u32]);
        self.0[start..][..text.len()].copy_from_slice(text.as_bytes());
    }

    #[inline(never)]
    fn number(&self, at: usize) -> u32 {
        self.0.get(at..).and_then(|from| from.first_chunk()).map_or(0, |bytes| u32::from_le_bytes(*bytes))
    }

    fn numbers<const COUNT: usize>(&self, from: usize) -> [u32; COUNT] {
        core::array::from_fn(|at| self.number(from + 4 * at))
    }

    /// A byte that is no letter ends it.
    #[inline(never)]
    fn text(&self, Place { length, start, room }: Place) -> &str {
        crate::text::letters(self.0.get(start..start + room).unwrap_or_default(), self.number(length) as usize)
    }

    /// It only has to tell a record from what memory has by chance, or from one that was not written to its end.
    fn sum(&self) -> u32 {
        let (numbers, _) = self.0[CAUSE..].as_chunks();
        numbers.iter().fold(0x811c_9dc5, |sum, number| {
            (sum ^ u32::from_le_bytes(*number)).wrapping_mul(0x0100_0193).rotate_left(5)
        })
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{borrow::ToOwned, vec::Vec};

    use super::*;

    fn record(cause: Cause) -> Record {
        let mut record = Record([0xcc; SIZE]);
        assert!(!record.is_there());
        record.write(&Facts {
            cause,
            uptime: 4000,
            stack_left: 90_000,
            registers: Registers {
                general: core::array::from_fn(|at| at as u32),
                stack: 0x2002_ff00,
                caller: 0x0800_1235,
                at: 0x0800_4321,
                status: 0x2100_0000,
            },
            trail: core::array::from_fn(|at| if at < 2 { 0x0800_0101 + at as u32 * 16 } else { 0 }),
            version: "0.1.0",
            build: 0x1a2b_3c4d,
            place: "0001a2c4 infrared",
            message: "não deu, 7",
            doing: "infrared.send",
            memory_left: Some(0),
            radio_core: RadioCore::Stopped(0x0803_1234),
        });
        record
    }

    #[test]
    fn a_record_is_new_once_and_waits_until_a_file_has_it() {
        let now = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 7 };
        let fault = Cause::Fault(Fault { status: 0x8200, address: Some(0x6000_0000) });
        for cause in [Cause::Panic, Cause::Stack, Cause::Hang, fault, Cause::Interrupt(12)] {
            let mut record = record(cause);
            assert_eq!((record.is_new(), record.told(), record.cause()), (true, None, cause));
            for at in CAUSE..SIZE {
                let mut broken = record;
                broken.0[at] ^= 1 << (at % 8);
                assert!(!broken.is_there(), "byte {at}");
            }
            // The first start says the date, and not a later one.
            for later in [now, Stamp { year: 2027, ..now }] {
                record.is_told(later);
                assert_eq!((record.is_there(), record.is_new(), record.told()), (true, false, Some(now)));
            }
            record.is_written();
            assert!(!record.is_there());
        }
    }

    #[test]
    fn a_developer_gets_every_number() {
        let lines = |cause| {
            let mut lines = Vec::new();
            record(cause).tell(&mut |line| lines.push(line.to_owned()));
            lines
        };
        let said = "não deu, 7, at 0001a2c4 infrared";
        let callers = "callers: 08000101 08000111";
        let around = "the radio core: stopped by itself at 0x08031234, 0 bytes of memory free, during infrared.send";
        assert_eq!(
            lines(Cause::Panic),
            [
                "panic, after 4000 s in 0.1.0, build 1a2b3c4d, with 90000 bytes of the stack never used",
                said,
                callers,
                around
            ]
        );
        assert_eq!(
            lines(Cause::Hang),
            [
                "a task hung, after 4000 s in 0.1.0, build 1a2b3c4d, with 90000 bytes of the stack never used",
                said,
                "at 08004321 called from 08001235, stack 2002ff00, status 21000000",
                "r0 to r12: 00000000 00000001 00000002 00000003 00000004 00000005 00000006 00000007 00000008 00000009 \
                 0000000a 0000000b 0000000c",
                callers,
                around,
            ]
        );
    }

    /// The bits are those of `CFSR` in the ARMv7-M manual, B3.2.15.
    #[test]
    fn a_stack_that_ran_over_is_told_from_other_faults() {
        let guard = 0x2000_8000..0x2000_8400;
        let say = |cause: Cause| {
            let mut words = Text::<96>::EMPTY;
            cause.say(&mut words.writes());
            words
        };
        let of = |status, address, stack| Cause::of_fault(Fault { status, address }, stack, guard.clone());
        // A write into the guard, and an interrupt that found no room for the registers.
        assert_eq!(of(0x82, Some(0x2000_83f0), 0x2000_83e0), Cause::Stack);
        assert_eq!(of(0x10, None, 0x2000_83c0), Cause::Stack);
        assert_eq!(
            say(of(0x82, Some(0x10), 0x2002_0000)).as_str(),
            "went through a null pointer, status 0x00000082, address 0x00000010"
        );
        assert_eq!(say(of(0x0001_0000, None, 0x2002_0000)).as_str(), "no such instruction, status 0x00010000");
    }

    #[test]
    fn knows_how_the_last_run_ended() {
        // PINRSTF comes with every reset of the chip, also with one from inside.
        const PIN: u32 = 1 << 26;
        assert_eq!(Last::from_flags(PIN | 1 << 27, true), Last::Off);
        assert_eq!(Last::from_flags(PIN | 1 << 28, true), Last::Crash);
        assert_eq!(Last::from_flags(PIN | 1 << 28, false), Last::Restart);
        assert_eq!(Last::from_flags(PIN | 1 << 29, false), Last::Hang);
        assert_eq!(Last::from_flags(PIN, false), Last::Reset);
    }
}
