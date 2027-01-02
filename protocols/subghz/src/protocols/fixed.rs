// SPDX-License-Identifier: GPL-3.0-only

//! What most remotes with a fixed code have in common: a start that is easy to tell, and bits of two pulses whose
//! lengths say which bit it is.
//!
//! What differs is data, so all of them share the same few instructions. A code that starts in a way of its own reads its
//! bits with [`pairs`](super::pairs).

use core::marker::PhantomData;

use oxiflipper_signal::{Level, Pulse};

use super::ansonic::Ansonic;
use super::{Bits, Found, Kind, Listener};
use crate::sender::Find;
use crate::{Code, Extra, Protocol};

/// How long a pulse may be, in microseconds, with the shortest and the longest that count.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Window {
    shortest: u16,
    longest: u16,
}

impl Window {
    /// Around a length. One that is off by the whole tolerance does not count, as in [`Pulse::is_near`].
    pub const fn near(expected: u32, tolerance: u32) -> Self {
        Self { shortest: (expected + 1).saturating_sub(tolerance) as u16, longest: (expected + tolerance - 1) as u16 }
    }

    /// Both of these count.
    pub const fn between(shortest: u32, longest: u32) -> Self {
        Self { shortest: shortest as u16, longest: longest as u16 }
    }

    /// Whatever lasts at least this long.
    pub const fn from(shortest: u32) -> Self {
        Self { shortest: shortest as u16, longest: u16::MAX }
    }

    const fn has(self, length: u16) -> bool {
        self.shortest <= length && length <= self.longest
    }
}

/// How a code is recognized.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape {
    /// Short pulses, high and low in turn, that wake the receiver up.
    pub preamble: Option<Preamble>,
    /// The level of the first pulse of the head. The others alternate.
    pub level: Level,
    /// What comes before the bits. It has at least one pulse.
    pub head: &'static [Window],
    /// Where the pulses fit both, it is this one.
    pub zero: [Window; 2],
    pub one: [Window; 2],
    pub end: End,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Preamble {
    pub pulse: Window,
    /// How many of them have to come. The first one is high.
    pub least: u8,
}

/// What comes instead of the next bit when the code is over.
#[derive(Clone, Copy, Debug)]
pub(crate) enum End {
    /// The first pulse of a pair.
    First(Window),
    /// The second pulse of a pair, whose first one is still a bit.
    Second(Window),
    /// The second pulse of a pair that is no bit.
    Stop(Window),
}

/// What is remembered of a code while it comes.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Hearing {
    bits: Bits,
    step: Step,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    /// After so many pulses of the preamble.
    Waiting(u8),
    /// For this pulse of the head.
    Head(u8),
    First,
    /// With the length of the first one.
    Second(u16),
}

impl Default for Step {
    fn default() -> Self {
        Self::Waiting(0)
    }
}

enum Heard {
    Nothing,
    /// The head is over, so a bit comes next.
    Head,
    Over(Bits),
}

impl Hearing {
    /// The caller makes sure that the levels alternate.
    fn hear(&mut self, shape: &Shape, pulse: Pulse) -> Heard {
        let length = u16::try_from(pulse.length()).unwrap_or(u16::MAX);
        match (self.step, shape.end) {
            (Step::Head(at), _) if shape.head.get(usize::from(at)).is_some_and(|window| window.has(length)) => {
                return self.after_head(shape, at);
            }
            (Step::First, End::First(end)) if end.has(length) => return self.over(shape, pulse),
            (Step::First, _) => {
                self.step = Step::Second(length);
                return Heard::Nothing;
            }
            (Step::Second(first), end) => {
                let fits = |pair: [Window; 2]| pair[0].has(first) && pair[1].has(length);
                let is_zero = fits(shape.zero);
                if is_zero || fits(shape.one) {
                    self.bits.push(!is_zero);
                    self.step = Step::First;
                    return Heard::Nothing;
                }
                let is_one = shape.one[0].has(first);
                match end {
                    // A pulse that fits both says nothing.
                    End::Second(end) if end.has(length) && is_one != shape.zero[0].has(first) => {
                        self.bits.push(is_one);
                        return self.over(shape, pulse);
                    }
                    End::Stop(end) if end.has(length) => return self.over(shape, pulse),
                    _ => {}
                }
            }
            _ => {}
        }
        self.wait(shape, pulse.level(), length)
    }

    /// The pulse may be the start of a code, also when it broke another one.
    fn wait(&mut self, shape: &Shape, level: Level, length: u16) -> Heard {
        let count = if let Step::Waiting(count) = self.step { count } else { 0 };
        let is_preamble = shape.preamble.is_some_and(|preamble| preamble.pulse.has(length));
        if is_preamble && (count > 0 || level == Level::High) {
            self.step = Step::Waiting(count.saturating_add(1));
            return Heard::Nothing;
        }
        let least = shape.preamble.map_or(0, |preamble| preamble.least);
        if level == shape.level && count >= least && shape.head[0].has(length) {
            return self.after_head(shape, 0);
        }
        self.step = Step::default();
        Heard::Nothing
    }

    /// After this pulse of the head.
    fn after_head(&mut self, shape: &Shape, at: u8) -> Heard {
        if usize::from(at) + 1 < shape.head.len() {
            self.step = Step::Head(at + 1);
            return Heard::Nothing;
        }
        *self = Self { bits: Bits::EMPTY, step: Step::First };
        Heard::Head
    }

    /// The end of a code is the head of the next one, when it has the level for it. How long it is does not matter then,
    /// because what ends a code is already sure to be no noise.
    fn over(&mut self, shape: &Shape, pulse: Pulse) -> Heard {
        let bits = self.bits;
        self.step = Step::default();
        if pulse.level() == shape.level && shape.preamble.is_none() {
            self.after_head(shape, 0);
        }
        Heard::Over(bits)
    }
}

/// What the key is in these bits, and how many the code has, when it is one and not only as long as one.
pub(crate) type Check = fn(Bits) -> Option<(u8, u64)>;

/// A protocol whose bits are pairs.
pub(crate) trait Paired: Kind {
    const PROTOCOL: Protocol;
    const SHAPE: &'static Shape;
    /// Whether the silence after a code is the start of the next one too. Most miss that one, as upstream has it, and a
    /// protocol that comes later in the list can be heard in between. A [`Repeated`] one that goes on also still counts
    /// the code before when another protocol was found since then.
    const GOES_ON: bool = false;
    /// None when all bits of that length are codes.
    const CHECK: Option<Check> = None;
}

/// What there is to know to hear a [`Paired`] protocol, so that one function hears all of them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Row {
    pub protocol: Protocol,
    goes_on: bool,
    shape: &'static Shape,
    check: Option<Check>,
}

impl Row {
    const fn of<P: Paired>() -> Self {
        Self { protocol: P::PROTOCOL, goes_on: P::GOES_ON, shape: P::SHAPE, check: P::CHECK }
    }

    pub const fn count(each: &[Option<Self>]) -> usize {
        let (mut count, mut at) = (0, 0);
        while at < each.len() {
            count += each[at].is_some() as usize;
            at += 1;
        }
        count
    }

    /// Only those that are there, in the same order.
    pub const fn all<const COUNT: usize>(each: &[Option<Self>]) -> [Self; COUNT] {
        let mut rows = [Self::of::<Ansonic>(); COUNT];
        let (mut count, mut at) = (0, 0);
        while at < each.len() {
            if let Some(row) = each[at] {
                rows[count] = row;
                count += 1;
            }
            at += 1;
        }
        rows
    }

    pub fn hear(&self, hearing: &mut Hearing, pulse: Pulse, found: &mut Found) {
        if let Heard::Over(bits) = hearing.hear(self.shape, pulse)
            && let Some((bits, key)) = self.code(bits)
        {
            found.code(bits, key);
            if !self.goes_on {
                *hearing = Hearing::default();
            }
        }
    }

    fn code(&self, bits: Bits) -> Option<(u8, u64)> {
        match self.check {
            Some(check) => check(bits),
            None => self.protocol.fits(bits.count().into()).then_some((bits.count(), bits.number())),
        }
    }
}

/// Hears a [`Paired`] protocol. Its [`Row`] says all of it, and what is remembered is a [`Hearing`] beside those of the
/// others.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears<P>(PhantomData<P>);

impl<P: Paired + Default> Listener for Ears<P> {
    const ROW: Option<Row> = Some(Row::of::<P>());
}

/// A protocol that says so little that one code alone could be noise. It only counts when it came twice.
pub(crate) trait Repeated: Paired {
    /// What its pulses say, from how long all of them were, from the start or the first bit on, and the silence after
    /// it.
    fn timed(_length: u32, _silence: u32) -> Extra {
        Extra::None
    }
}

/// Hears a [`Repeated`] protocol.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct EarsForTwo<P>(Twice, PhantomData<P>);

/// What is remembered until a code comes again.
#[derive(Clone, Copy, Default, Debug)]
struct Twice {
    hearing: Hearing,
    length: u32,
    /// The last code. No such protocol has a longer one.
    last: u32,
}

impl Twice {
    fn hear(&mut self, row: &Row, timed: fn(u32, u32) -> Extra, pulse: Pulse, found: &mut Found) {
        match self.hearing.hear(row.shape, pulse) {
            Heard::Nothing => self.length = self.length.saturating_add(pulse.length()),
            // A start that is high belongs to the code, and the silence before it does not.
            Heard::Head => self.length = if pulse.level() == Level::High { pulse.length() } else { 0 },
            Heard::Over(bits) => {
                let length = core::mem::take(&mut self.length);
                let Some((bits, key)) = row.code(bits) else { return };
                let is_new = core::mem::replace(&mut self.last, key as u32) != self.last;
                if !is_new && self.last != 0 {
                    found.code_with(bits, key, timed(length, pulse.length()));
                    if !row.goes_on {
                        self.hearing = Hearing::default();
                    }
                }
            }
        }
    }
}

impl<P: Repeated + Default> Listener for EarsForTwo<P> {
    fn hear(&mut self, pulse: Pulse, found: &mut Found) {
        self.0.hear(&const { Row::of::<P>() }, P::timed, pulse, found);
    }

    fn reset(&mut self) {
        self.0 = Twice { last: if P::GOES_ON { self.0.last } else { 0 }, ..Twice::default() };
    }
}

/// How a code is sent.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sent {
    pub head: &'static [Pulse],
    pub zero: [Pulse; 2],
    pub one: [Pulse; 2],
    /// Takes the place of the very last pulse of the bits.
    pub last: Option<Pulse>,
    /// How often the bits come after one head.
    pub rounds: u32,
    pub tail: &'static [Pulse],
}

impl Sent {
    /// For the fields that a protocol does not name.
    pub const ONCE: Self =
        Self { head: &[], zero: [Pulse::low(0); 2], one: [Pulse::low(0); 2], last: None, rounds: 1, tail: &[] };

    pub fn pulse(&self, code: &Code, at: u32) -> Option<Pulse> {
        self.find(code.key(), code.bits().into(), &mut Find(at))
    }

    pub fn find(&self, number: u64, bits: u32, find: &mut Find) -> Option<Pulse> {
        find.pulses(self.head).or_else(|| self.bits(number, bits, find)).or_else(|| find.pulses(self.tail))
    }

    fn bits(&self, number: u64, bits: u32, find: &mut Find) -> Option<Pulse> {
        let length = bits * 2;
        let Some(after) = find.0.checked_sub(length * self.rounds) else {
            let at = find.0 % length;
            let last = self.last.filter(|_| at + 1 == length);
            return last.or_else(|| Find(at).pairs(number, bits, self.zero, self.one));
        };
        find.0 = after;
        None
    }
}
