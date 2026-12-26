// SPDX-License-Identifier: GPL-3.0-only

//! What is kept when the firmware stops by mistake, and told after the start. It lies in memory that a restart does not
//! touch, as plain words, because what is there after the power was gone can be anything.

use core::{fmt, ops::Range};

use crate::Text;

/// How long the record is, in words.
pub const WORDS: usize = 96;
/// How many callers it has, at most.
pub const DEPTH: usize = 16;

/// The first words. The emulator's script looks for them to see that a firmware crashed.
const MARK: [u32; 3] = [u32::from_le_bytes(*b"oxi "), u32::from_le_bytes(*b"cras"), u32::from_le_bytes(*b"h 1\0")];
/// The mark, then whether it was told, then the sum of all that follows.
const TOLD: usize = MARK.len();
const SUM: usize = TOLD + 1;
const BODY: usize = SUM + 1;

const VERSION: usize = 16;
const PLACE: usize = 48;
const MESSAGE: usize = 96;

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
        match self {
            Self::Panic => f.write_str("panic"),
            Self::Stack => f.write_str("the stack ran over"),
            Self::Hang => f.write_str("a task hung"),
            Self::Fault(fault) => {
                write!(f, "{}, status {:#010x}", fault.name(), fault.status)?;
                fault.address.map_or(Ok(()), |address| write!(f, ", address {address:#010x}"))
            }
            Self::Interrupt(number) => write!(f, "nobody handles interrupt {number}"),
        }
    }
}

impl Record {
    pub fn write(&self, words: &mut [u32; WORDS]) {
        let registers = &self.registers;
        let texts = [self.version.as_str(), self.place.as_str(), self.message.as_str()].map(str::as_bytes);
        let numbers = [self.uptime, self.stack_left];
        let others = [registers.stack, registers.caller, registers.at, registers.status];
        let lengths = texts.map(|text| text.len() as u32);
        let bytes = texts.into_iter().zip([VERSION, PLACE, MESSAGE]).flat_map(|(text, room)| {
            (0..room / 4).map(move |at| {
                u32::from_le_bytes(core::array::from_fn(|byte| text.get(at * 4 + byte).copied().unwrap_or_default()))
            })
        });
        let all =
            self.cause.words().into_iter().chain(numbers).chain(registers.general).chain(others).chain(self.trail);
        let body = &mut words[BODY..];
        body.fill(0);
        body.iter_mut().zip(all.chain(lengths).chain(bytes)).for_each(|(to, from)| *to = from);
        words[..TOLD].copy_from_slice(&MARK);
        words[TOLD] = 0;
        words[SUM] = sum(&words[BODY..]);
    }

    /// The record that is there and was not told yet. From here on it was.
    pub fn take(words: &mut [u32; WORDS]) -> Option<Self> {
        if words[..TOLD] != MARK || words[TOLD] != 0 || words[SUM] != sum(&words[BODY..]) {
            return None;
        }
        words[TOLD] = 1;
        let mut rest = words[BODY..].iter().copied();
        let mut next = || rest.next().unwrap_or_default();
        let cause = Cause::from_words(core::array::from_fn(|_| next()))?;
        let (uptime, stack_left) = (next(), next());
        let registers = Registers {
            general: core::array::from_fn(|_| next()),
            stack: next(),
            caller: next(),
            at: next(),
            status: next(),
        };
        let trail = core::array::from_fn(|_| next());
        let [version, place, message] = core::array::from_fn(|_| next() as usize);
        Some(Self {
            cause,
            uptime,
            stack_left,
            registers,
            trail,
            version: text(version, &mut next),
            place: text(place, &mut next),
            message: text(message, &mut next),
        })
    }

    /// What a developer reads. Each line is only made when its turn comes, because all of them take 1 KB of the stack.
    pub fn lines(&self) -> impl Iterator<Item = Text<{ crate::log::LONGEST }>> {
        [About::What, About::Why, About::Place, About::Registers, About::Callers]
            .into_iter()
            .filter_map(|about| self.line(about))
    }

    #[inline(never)]
    fn line(&self, about: About) -> Option<Text<{ crate::log::LONGEST }>> {
        let Self { cause, uptime, stack_left, registers, trail, version, place, message } = self;
        let Registers { general, stack, caller, at, status } = registers;
        let numbers = |name: &'static str, numbers: &[u32]| {
            let mut line = Text::from_format(format_args!("{name}"));
            numbers.iter().for_each(|number| line.push(Text::<9>::from_format(format_args!(" {number:08x}")).as_str()));
            line
        };
        // A panic is an ordinary call, and says where it was.
        let is_panic = *cause == Cause::Panic;
        match about {
            About::What => Some(Text::from_format(format_args!(
                "{cause}, after {uptime} s in {version}, with {stack_left} bytes of the stack never used"
            ))),
            About::Why => (!message.as_str().is_empty() || !place.as_str().is_empty())
                .then(|| Text::from_format(format_args!("{message}, at {place}"))),
            About::Place => (!is_panic).then(|| {
                Text::from_format(format_args!(
                    "at {at:08x} called from {caller:08x}, stack {stack:08x}, status {status:08x}"
                ))
            }),
            About::Registers => (!is_panic).then(|| numbers("r0 to r12:", general)),
            About::Callers => {
                let known = trail.iter().position(|caller| *caller == 0).unwrap_or(DEPTH);
                (known != 0).then(|| numbers("callers:", &trail[..known]))
            }
        }
    }
}

/// What one of the [`Record::lines`] is about.
#[derive(Clone, Copy)]
enum About {
    What,
    Why,
    Place,
    Registers,
    Callers,
}

fn text<const ROOM: usize>(length: usize, next: &mut impl FnMut() -> u32) -> Text<ROOM> {
    let mut bytes = [0; ROOM];
    bytes.chunks_mut(4).for_each(|part| part.copy_from_slice(&next().to_le_bytes()[..part.len()]));
    Text::from_bytes(&bytes[..length.min(ROOM)])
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
        }
    }

    #[test]
    fn a_record_is_told_once_and_only_when_it_is_whole() {
        let fault = Cause::Fault(Fault { status: 0x8200, address: Some(0x6000_0000) });
        for cause in [Cause::Panic, Cause::Stack, Cause::Hang, fault, Cause::Interrupt(12)] {
            let mut words = [0xcccc_cccc; WORDS];
            assert_eq!(Record::take(&mut words), None);
            record(cause).write(&mut words);
            assert_eq!(Record::take(&mut words.clone()), Some(record(cause)));
            for at in BODY..WORDS {
                let mut broken = words;
                broken[at] ^= 1 << (at % 32);
                assert_eq!(Record::take(&mut broken), None, "word {at}");
            }
            assert!(Record::take(&mut words).is_some() && Record::take(&mut words).is_none());
        }
    }

    #[test]
    fn a_developer_gets_every_number() {
        let lines = |cause| record(cause).lines().map(|line| line.to_string()).collect::<Vec<_>>();
        let said = "não deu, 7, at firmware/src/display.rs:88";
        let callers = "callers: 08000101 08000111";
        assert_eq!(
            lines(Cause::Panic),
            ["panic, after 4000 s in 0.1.0, with 90000 bytes of the stack never used", said, callers]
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
