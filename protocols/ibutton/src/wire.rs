// SPDX-License-Identifier: GPL-3.0-only

//! The 1-Wire bus from the side that asks.

use oxiflipper_signal::Level;

/// What the wire does next: it is pulled low for some time, and then left alone.
///
/// A bit is one slot, whoever sends it, and so is a reset. The wire may stay high for longer than `rest` asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    /// Not at all when it is zero: this is only a look.
    pub low: u32,
    /// When to look at the wire, counted from when it was let go.
    pub look: Option<u32>,
    /// For how long nothing happens after the look, or after the wire was let go.
    pub rest: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Speed {
    Regular,
    /// About eight times as fast. A key only listens to it after it was told to.
    Overdrive,
    /// Longer pulses, which upstream found that a TM01x wants.
    Tm01x,
}

struct Times {
    one: u32,
    after_one: u32,
    zero: u32,
    after_zero: u32,
    look: u32,
    after_look: u32,
    before_reset: u32,
    reset: u32,
    presence: u32,
    after_presence: u32,
}

impl Speed {
    /// The first two are from application note 126 of Maxim, with the changes that upstream made.
    const fn times(self) -> &'static Times {
        match self {
            Self::Regular => &Times {
                one: 9,
                after_one: 64,
                zero: 64,
                after_zero: 14,
                look: 9,
                after_look: 55,
                before_reset: 2,
                reset: 480,
                presence: 70,
                after_presence: 410,
            },
            Self::Overdrive => &Times {
                one: 1,
                after_one: 8,
                zero: 8,
                after_zero: 3,
                look: 1,
                after_look: 7,
                before_reset: 3,
                reset: 70,
                presence: 9,
                after_presence: 40,
            },
            Self::Tm01x => &Times {
                one: 5,
                after_one: 80,
                zero: 70,
                after_zero: 10,
                look: 5,
                after_look: 70,
                before_reset: 2,
                reset: 740,
                presence: 140,
                after_presence: 410,
            },
        }
    }
}

impl Times {
    const fn write(&self, bit: bool) -> Slot {
        let (low, rest) = if bit { (self.one, self.after_one) } else { (self.zero, self.after_zero) };
        Slot { low, look: None, rest }
    }

    const fn read(&self) -> Slot {
        Slot { low: self.one, look: Some(self.look), rest: self.after_look }
    }
}

/// Something to do on the wire that has one answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Op {
    pub act: Act,
    pub speed: Speed,
    /// For how much longer the wire is left alone at the end.
    pub pause: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Reset,
    /// The lowest bit goes first.
    Write(u8),
    WriteBit(bool),
    Read,
    ReadBit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    /// What was written has none.
    Nothing,
    /// Whether a key said that it is there.
    Present(bool),
    /// Something holds the wire low, so nobody can talk on it.
    Held,
    Byte(u8),
    Bit(bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step<T> {
    Do(Op),
    Done(T),
}

/// A conversation with a key, by whoever asks.
pub trait Job {
    type Outcome;

    /// The first step, and the first one again when it is done another time.
    fn begin(&mut self) -> Step<Self::Outcome>;

    /// The step after the one that had this answer.
    fn go_on(&mut self, answer: Answer) -> Step<Self::Outcome>;
}

/// Turns a [`Job`] into slots, and what was seen in them into its answers.
///
/// ```
/// # use oxiflipper_ibutton::{Host, Job, Slot};
/// # use oxiflipper_signal::Level;
/// fn run<J: Job>(host: &mut Host<J>, mut wire: impl FnMut(Slot) -> Level) {
///     while let Some(slot) = host.slot() {
///         host.saw(wire(slot));
///     }
/// }
/// ```
#[derive(Debug)]
pub struct Host<J: Job> {
    job: J,
    step: Step<J::Outcome>,
    progress: Progress,
}

impl<J: Job> Host<J> {
    pub fn new(mut job: J) -> Self {
        let step = job.begin();
        Self { job, step, progress: Progress::NONE }
    }

    /// Starts over, such as after no key was there. The job may still know what it learned.
    pub fn again(&mut self) {
        self.step = self.job.begin();
        self.progress = Progress::NONE;
    }

    pub const fn job(&self) -> &J {
        &self.job
    }

    /// What came out, once there is no slot left.
    pub const fn outcome(&self) -> Option<&J::Outcome> {
        match &self.step {
            Step::Do(_) => None,
            Step::Done(outcome) => Some(outcome),
        }
    }

    /// The slot to do now. It stays the same until [`saw`](Self::saw) is called.
    pub fn slot(&self) -> Option<Slot> {
        match &self.step {
            Step::Do(op) => Some(self.progress.slot(op)),
            Step::Done(_) => None,
        }
    }

    /// The level that the wire had at the look of the slot. After one without a look, it does not matter.
    pub fn saw(&mut self, level: Level) {
        if let Step::Do(op) = &self.step
            && let Some(answer) = self.progress.saw(op.act, level == Level::High)
        {
            self.step = self.job.go_on(answer);
            self.progress = Progress::NONE;
        }
    }
}

/// How far an [`Op`] is. It does not know the job, so that the program has it once and not for each of them.
#[derive(Debug)]
struct Progress {
    /// How many bits were moved, or how often the wire was looked at before a reset.
    count: u8,
    value: u8,
    is_free: bool,
}

/// How often to look for a wire that nobody holds, 2 us apart, before giving up on it.
const LOOKS: u8 = 125;

impl Progress {
    const NONE: Self = Self { count: 0, value: 0, is_free: false };

    fn slot(&self, op: &Op) -> Slot {
        let times = op.speed.times();
        let (mut slot, is_last) = match op.act {
            Act::Reset if !self.is_free => (Slot { low: 0, look: Some(0), rest: times.before_reset }, false),
            Act::Reset => (Slot { low: times.reset, look: Some(times.presence), rest: times.after_presence }, true),
            Act::Write(byte) => (times.write(byte >> self.count & 1 == 1), self.count == 7),
            Act::WriteBit(bit) => (times.write(bit), true),
            Act::Read => (times.read(), self.count == 7),
            Act::ReadBit => (times.read(), true),
        };
        if is_last {
            slot.rest += op.pause;
        }
        slot
    }

    /// The answer, once it is whole.
    fn saw(&mut self, act: Act, bit: bool) -> Option<Answer> {
        self.count += 1;
        self.value = self.value >> 1 | u8::from(bit) << 7;
        match act {
            Act::Reset if !self.is_free => {
                self.is_free = bit;
                (!bit && self.count == LOOKS).then_some(Answer::Held)
            }
            Act::Reset => Some(Answer::Present(!bit)),
            Act::WriteBit(_) => Some(Answer::Nothing),
            Act::ReadBit => Some(Answer::Bit(bit)),
            Act::Write(_) => (self.count == 8).then_some(Answer::Nothing),
            Act::Read => (self.count == 8).then_some(Answer::Byte(self.value)),
        }
    }
}
