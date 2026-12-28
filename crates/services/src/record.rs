// SPDX-License-Identifier: GPL-3.0-only

//! What is kept when the firmware stops by mistake, and told after the start. It lies in memory that a restart does not
//! touch, as plain words, because what is there after the power was gone can be anything. It stays there, through more
//! restarts, until a file has it.

use core::{
    fmt::{self, Write},
    ops::Range,
};

use crate::{
    Text,
    calendar::{Stamp, at, seconds},
};

/// How long the record is, in words.
pub const WORDS: usize = 96;
/// How many callers it has, at most.
pub const DEPTH: usize = 16;

/// The first words. The emulator's script looks for them to see that a firmware crashed.
const MARK: [u32; 3] = [u32::from_le_bytes(*b"oxi "), u32::from_le_bytes(*b"cras"), u32::from_le_bytes(*b"h 1\0")];
/// The mark, then what became of it, then the sum of all that follows.
const STATE: usize = MARK.len();
const SUM: usize = STATE + 1;
const BODY: usize = SUM + 1;

const VERSION: usize = 16;
const PLACE: usize = 48;
const MESSAGE: usize = 96;
const DOING: usize = 20;

/// What became of a record. A word that is neither of these is the date of the start that told it.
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
    /// The firmware found that something is not as it has to be, and says so in the message.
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
pub struct Record {
    pub cause: Cause,
    /// How long the device was on, in seconds.
    pub uptime: u32,
    /// The least of the stack that was ever free, in bytes.
    pub stack_left: u32,
    pub registers: Registers,
    /// Who called whom, from the last one. Some of them may be left over from calls that had ended.
    pub trail: [u32; DEPTH],
    pub version: Text<VERSION>,
    /// The file and the line where a panic was.
    pub place: Text<PLACE>,
    pub message: Text<MESSAGE>,
    /// The screen or the work that was on. Nothing when nobody said it.
    pub doing: Text<DOING>,
    /// What was free of the memory that comes and goes, in bytes, when somebody said it.
    pub memory_left: Option<u32>,
    pub radio_core: RadioCore,
}

/// A record that is there, and what became of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub record: Record,
    /// The date of the start that told it, a moment after it was made. None when this start is the first after it.
    pub told: Option<Stamp>,
}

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

    const fn words(self) -> [u32; 4] {
        match self {
            Self::Panic => [1, 0, 0, 0],
            Self::Stack => [2, 0, 0, 0],
            Self::Hang => [3, 0, 0, 0],
            Self::Fault(Fault { status, address: Some(address) }) => [4, status, 1, address],
            Self::Fault(Fault { status, address: None }) => [4, status, 0, 0],
            Self::Interrupt(number) => [5, number as u32, 0, 0],
        }
    }

    const fn from_words(words: [u32; 4]) -> Option<Self> {
        Some(match words {
            [1, ..] => Self::Panic,
            [2, ..] => Self::Stack,
            [3, ..] => Self::Hang,
            [4, status, 0, _] => Self::Fault(Fault { status, address: None }),
            [4, status, _, address] => Self::Fault(Fault { status, address: Some(address) }),
            [5, number, ..] => Self::Interrupt(number as u16),
            _ => return None,
        })
    }
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Panic => "panic",
            Self::Stack => "the stack ran over",
            Self::Hang => "a task hung",
            Self::Fault(fault) => fault.name(),
            Self::Interrupt(_) => "nobody handles interrupt ",
        })?;
        match self {
            Self::Panic | Self::Stack | Self::Hang => Ok(()),
            Self::Fault(Fault { status, address }) => {
                write!(f, ", status {status:#010x}")?;
                address.map_or(Ok(()), |address| write!(f, ", address {address:#010x}"))
            }
            Self::Interrupt(number) => number.fmt(f),
        }
    }
}

impl fmt::Display for RadioCore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => f.write_str("off"),
            Self::Running => f.write_str("running"),
            Self::Stopped(at) => write!(f, "stopped by itself at {at:#010x}"),
        }
    }
}

impl Record {
    /// Nothing noticed that nothing ran any more, until the watchdog of the chip did. So there is only this to say.
    pub fn of_a_silent_hang(version: Text<VERSION>) -> Self {
        Self {
            cause: Cause::Hang,
            uptime: 0,
            stack_left: 0,
            registers: Registers::default(),
            trail: [0; DEPTH],
            version,
            place: Text::EMPTY,
            message: Text::start_of("nothing ran any more, so nothing else could be kept"),
            doing: Text::EMPTY,
            memory_left: None,
            radio_core: RadioCore::Off,
        }
    }

    /// Whether it is [`Record::of_a_silent_hang`], where no number means anything.
    pub fn is_silent(&self) -> bool {
        self.cause == Cause::Hang && self.registers == Registers::default()
    }

    pub fn write(&self, words: &mut [u32; WORDS]) {
        const { assert!(BODY + 4 + 2 + 13 + 4 + DEPTH + 3 + (VERSION + PLACE + MESSAGE) / 4 + 3 + DOING / 4 <= WORDS) };
        let Registers { general, stack, caller, at, status } = &self.registers;
        let [version, place, message, doing] =
            [self.version.as_str(), self.place.as_str(), self.message.as_str(), self.doing.as_str()];
        words.fill(0);
        let mut to = Rest(&mut words[BODY..]);
        to.put(&self.cause.words());
        to.put(&[self.uptime, self.stack_left]);
        to.put(general);
        to.put(&[*stack, *caller, *at, *status]);
        to.put(&self.trail);
        to.put(&[version, place, message].map(|text| text.len() as u32));
        for (text, room) in [(version, VERSION), (place, PLACE), (message, MESSAGE)] {
            to.put_text(text, room);
        }
        // These came later, and a record of an older version has zeros there.
        let memory_left = self.memory_left.map_or(0, |left| left.saturating_add(1));
        let radio_core = match self.radio_core {
            RadioCore::Off => 0,
            RadioCore::Running => 1,
            RadioCore::Stopped(at) => at.max(2),
        };
        to.put(&[memory_left, radio_core, doing.len() as u32]);
        to.put_text(doing, DOING);
        words[..STATE].copy_from_slice(&MARK);
        words[STATE] = NEW;
        words[SUM] = sum(&words[BODY..]);
    }

    /// The start that found it new told it, at this moment.
    pub fn is_told(words: &mut [u32; WORDS], now: Stamp) {
        if words[STATE] == NEW {
            words[STATE] = seconds(now).unwrap_or_default().max(WRITTEN + 1);
        }
    }

    /// A file has it, and it is not needed here any more.
    pub fn is_written(words: &mut [u32; WORDS]) {
        words[STATE] = WRITTEN;
    }

    /// What became of the record that is there, unless a file has it.
    fn state(words: &[u32; WORDS]) -> Option<u32> {
        let state = words[STATE];
        let is_there = words[..STATE] == MARK && state != WRITTEN && words[SUM] == sum(&words[BODY..]);
        is_there.then_some(state)
    }

    /// Whether there is one that no start told.
    pub fn is_new(words: &[u32; WORDS]) -> bool {
        Self::state(words) == Some(NEW)
    }

    /// The record that is there, unless a file has it.
    pub fn find(words: &[u32; WORDS]) -> Option<Found> {
        let state = Self::state(words)?;
        let record = Self::read(Words(&words[BODY..]))?;
        Some(Found { record, told: (state != NEW).then(|| at(state)) })
    }

    fn read(mut from: Words<'_>) -> Option<Self> {
        let cause = Cause::from_words(from.some())?;
        let [uptime, stack_left] = from.some();
        let general = from.some();
        let [stack, caller, at, status] = from.some();
        let trail = from.some();
        let [version, place, message] = from.some();
        let version = from.text(version);
        let place = from.text(place);
        let message = from.text(message);
        let [memory_left, radio_core, doing] = from.some();
        Some(Self {
            cause,
            uptime,
            stack_left,
            registers: Registers { general, stack, caller, at, status },
            trail,
            version,
            place,
            message,
            doing: from.text(doing),
            memory_left: memory_left.checked_sub(1),
            radio_core: match radio_core {
                0 => RadioCore::Off,
                1 => RadioCore::Running,
                at => RadioCore::Stopped(at),
            },
        })
    }

    /// What a developer reads. Each line is only made when its turn comes, because all of them take 1 KB of the stack.
    pub fn lines(&self) -> impl Iterator<Item = Text<{ crate::log::LONGEST }>> {
        [About::What, About::Why, About::Place, About::Registers, About::Callers, About::Around]
            .into_iter()
            .filter_map(|about| self.line(about))
    }

    #[inline(never)]
    fn line(&self, about: About) -> Option<Text<{ crate::log::LONGEST }>> {
        let Self { registers, trail, place, message, doing, .. } = self;
        let Registers { general, stack, caller, at, status } = registers;
        // A panic is an ordinary call, and says where it was.
        let is_panic = self.cause == Cause::Panic;
        let callers = &trail[..trail.iter().position(|caller| *caller == 0).unwrap_or(DEPTH)];
        let is_there = match about {
            About::What => true,
            About::Why => !message.as_str().is_empty() || !place.as_str().is_empty(),
            About::Place | About::Registers => !is_panic,
            About::Callers => !callers.is_empty(),
            About::Around => !self.is_silent(),
        };
        if !is_there {
            return None;
        }
        let mut line = Text::EMPTY;
        let to: &mut dyn Write = &mut line;
        // What does not fit is cut off, and that is no error.
        let _ = match about {
            About::What => write!(
                to,
                "{}, after {} s in {}, with {} bytes of the stack never used",
                self.cause, self.uptime, self.version, self.stack_left
            ),
            About::Why => write!(to, "{message}, at {place}"),
            About::Place => {
                write!(to, "at {at:08x} called from {caller:08x}, stack {stack:08x}, status {status:08x}")
            }
            About::Registers => numbers(to, "r0 to r12:", general),
            About::Callers => numbers(to, "callers:", callers),
            About::Around => {
                let _ = write!(to, "the radio core: {}", self.radio_core);
                if let Some(left) = self.memory_left {
                    let _ = write!(to, ", {left} bytes of memory free");
                }
                if doing.as_str().is_empty() { Ok(()) } else { write!(to, ", during {doing}") }
            }
        };
        Some(line)
    }
}

fn numbers(to: &mut dyn Write, name: &str, numbers: &[u32]) -> fmt::Result {
    to.write_str(name)?;
    numbers.iter().try_for_each(|number| write!(to, " {number:08x}"))
}

/// What one of the [`Record::lines`] is about.
#[derive(Clone, Copy)]
enum About {
    What,
    Why,
    Place,
    Registers,
    Callers,
    Around,
}

/// What a record did not fill yet, which is all zeros.
struct Rest<'w>(&'w mut [u32]);

impl Rest<'_> {
    fn next(&mut self, count: usize) -> &mut [u32] {
        self.0.split_off_mut(..count).unwrap_or_default()
    }

    #[inline(never)]
    fn put(&mut self, words: &[u32]) {
        self.next(words.len()).iter_mut().zip(words).for_each(|(to, from)| *to = *from);
    }

    #[inline(never)]
    fn put_text(&mut self, text: &str, room: usize) {
        let to = self.next(room / 4);
        text.bytes().enumerate().for_each(|(at, byte)| to[at / 4] |= u32::from(byte) << (at % 4 * 8));
    }
}

/// What of a record was not read yet.
struct Words<'w>(&'w [u32]);

impl Words<'_> {
    #[inline(never)]
    fn next(&mut self) -> u32 {
        self.0.split_off_first().copied().unwrap_or_default()
    }

    fn some<const COUNT: usize>(&mut self) -> [u32; COUNT] {
        let mut some = [0; COUNT];
        some.iter_mut().for_each(|word| *word = self.next());
        some
    }

    fn text<const ROOM: usize>(&mut self, length: u32) -> Text<ROOM> {
        Text::filled(length as usize, |bytes| self.bytes(bytes))
    }

    #[inline(never)]
    fn bytes(&mut self, to: &mut [u8]) {
        to.chunks_mut(4).for_each(|part| part.copy_from_slice(&self.next().to_le_bytes()[..part.len()]));
    }
}

/// It only has to tell a record from what memory has by chance, or from one that was not written to its end.
fn sum(words: &[u32]) -> u32 {
    words.iter().fold(0x811c_9dc5, |sum, word| (sum ^ word).wrapping_mul(0x0100_0193).rotate_left(5))
}

/// Where the core goes on after a call, from everything on the stack: the addresses in the code with a call right before
/// them. `before` gives the two halves of the four bytes before an address in the code, and nothing for any other.
pub fn trail(stack: impl Iterator<Item = u32>, before: impl Fn(u32) -> Option<[u16; 2]>) -> [u32; DEPTH] {
    let is_return = |word: &u32| {
        word & 1 == 1
            && before(word & !1).is_some_and(|[first, second]| {
                // BL, or BLX with a register.
                first & 0xf800 == 0xf000 && second & 0xd000 == 0xd000 || second & 0xff87 == 0x4780
            })
    };
    let mut trail = [0; DEPTH];
    trail.iter_mut().zip(stack.filter(is_return)).for_each(|(to, from)| *to = from);
    trail
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{string::ToString, vec::Vec};

    use super::*;

    fn record(cause: Cause) -> Record {
        Record {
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
            version: Text::from_format(format_args!("0.1.0")),
            place: Text::end_of("firmware/src/display.rs:88"),
            message: Text::from_format(format_args!("não deu, {}", 7)),
            doing: Text::from_format(format_args!("infrared.send")),
            memory_left: Some(0),
            radio_core: RadioCore::Stopped(0x0803_1234),
        }
    }

    #[test]
    fn a_record_is_new_once_and_waits_until_a_file_has_it() {
        let now = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 7 };
        let fault = Cause::Fault(Fault { status: 0x8200, address: Some(0x6000_0000) });
        for cause in [Cause::Panic, Cause::Stack, Cause::Hang, fault, Cause::Interrupt(12)] {
            let mut words = [0xcccc_cccc; WORDS];
            assert_eq!(Record::find(&words), None);
            record(cause).write(&mut words);
            assert_eq!(Record::find(&words), Some(Found { record: record(cause), told: None }));
            for at in BODY..WORDS {
                let mut broken = words;
                broken[at] ^= 1 << (at % 32);
                assert_eq!(Record::find(&broken), None, "word {at}");
            }
            // The first start says the date, and not a later one.
            for later in [now, Stamp { year: 2027, ..now }] {
                Record::is_told(&mut words, later);
                assert_eq!(Record::find(&words), Some(Found { record: record(cause), told: Some(now) }));
            }
            Record::is_written(&mut words);
            assert_eq!(Record::find(&words), None);
        }
    }

    #[test]
    fn a_developer_gets_every_number() {
        let lines = |cause| record(cause).lines().map(|line| line.to_string()).collect::<Vec<_>>();
        let said = "não deu, 7, at firmware/src/display.rs:88";
        let callers = "callers: 08000101 08000111";
        let around = "the radio core: stopped by itself at 0x08031234, 0 bytes of memory free, during infrared.send";
        assert_eq!(
            lines(Cause::Panic),
            ["panic, after 4000 s in 0.1.0, with 90000 bytes of the stack never used", said, callers, around]
        );
        assert_eq!(
            lines(Cause::Hang),
            [
                "a task hung, after 4000 s in 0.1.0, with 90000 bytes of the stack never used",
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
        let of = |status, address, stack| Cause::of_fault(Fault { status, address }, stack, guard.clone());
        // A write into the guard, and an interrupt that found no room for the registers.
        assert_eq!(of(0x82, Some(0x2000_83f0), 0x2000_83e0), Cause::Stack);
        assert_eq!(of(0x10, None, 0x2000_83c0), Cause::Stack);
        assert_eq!(
            of(0x82, Some(0x10), 0x2002_0000).to_string(),
            "went through a null pointer, status 0x00000082, address 0x00000010"
        );
        assert_eq!(of(0x0001_0000, None, 0x2002_0000).to_string(), "no such instruction, status 0x00010000");
    }

    /// `bl` is 0xf7ff 0xfffe with nothing filled in, and `blx r3` is 0x4798, as an assembler makes them.
    #[test]
    fn the_trail_has_only_what_follows_a_call() {
        let code = |address| match address {
            0x0800_0100 => Some([0xf7ff, 0xfffe]),
            0x0800_0200 => Some([0x0000, 0x4798]),
            0x0800_0300 => Some([0x4604, 0x2000]),
            _ => None,
        };
        let stack = [0x0800_0101, 7, 0x0800_0301, 0x0800_0200, 0x2000_0001, 0x0800_0201];
        assert_eq!(trail(stack.into_iter(), code)[..3], [0x0800_0101, 0x0800_0201, 0]);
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
