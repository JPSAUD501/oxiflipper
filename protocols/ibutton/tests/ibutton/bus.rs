// SPDX-License-Identifier: GPL-3.0-only

//! One wire with a reader and some keys on it, with the times that each of them asks for.

use oxiflipper_edges::Key as _;
use oxiflipper_ibutton::{Act, Answer, Hold, Host, Job, Op, Slave, Slot, Step};
use oxiflipper_signal::Level;

pub struct Bus<'a> {
    pub keys: Vec<Slave<'a>>,
    /// How many slots were done.
    pub slots: usize,
    /// The keys are gone after this many slots.
    pub leaves_at: usize,
    /// In these slots the reader sees the opposite of what is there.
    pub noise: Vec<usize>,
}

impl<'a> Bus<'a> {
    pub fn new(keys: impl IntoIterator<Item = Slave<'a>>) -> Self {
        Self { keys: keys.into_iter().collect(), slots: 0, leaves_at: usize::MAX, noise: Vec::new() }
    }

    /// Carries out a job, as the driver does.
    pub fn run<J: Job>(&mut self, host: &mut Host<J>) {
        while let Some(slot) = host.slot() {
            let level = self.slot(slot);
            let level = if self.noise.contains(&self.slots) { !level } else { level };
            host.saw(level);
            self.slots += 1;
        }
    }

    pub fn slot(&mut self, slot: Slot) -> Level {
        if slot.low == 0 || self.slots >= self.leaves_at {
            return Level::High;
        }
        let low = self.keys.iter().filter_map(Slave::answer).fold(slot.low, u32::max);
        let holds: Vec<Hold> = self.keys.iter_mut().filter_map(|key| key.rose(low)).collect();
        // Several pulses that overlap are one.
        let from = low + holds.iter().map(|hold| hold.after).min().unwrap_or(0);
        let to = low + holds.iter().map(|hold| hold.after + hold.low).max().unwrap_or(0);
        if !holds.is_empty() {
            for key in &mut self.keys {
                assert_eq!(key.rose(to - from), None);
            }
        }
        let look = slot.low + slot.look.unwrap_or(0);
        assert!(to <= slot.low + slot.look.unwrap_or(0) + slot.rest, "the next slot would start in this one");
        if look < low || (from..to).contains(&look) { Level::Low } else { Level::High }
    }
}

/// Does a job with made-up answers. Gives everything that it asked for, and what came out.
pub fn script<J: Job>(job: &mut J, mut answer: impl FnMut(Op) -> Answer) -> (Vec<Op>, J::Outcome) {
    let mut ops = Vec::new();
    let mut step = job.begin();
    loop {
        match step {
            Step::Do(op) => {
                ops.push(op);
                step = job.go_on(answer(op));
            }
            Step::Done(outcome) => return (ops, outcome),
        }
    }
}

/// The answer of a wire on which a key is, and says only ones.
pub const fn silence(op: Op) -> Answer {
    match op.act {
        Act::Reset => Answer::Present(true),
        Act::Write(_) | Act::WriteBit(_) => Answer::Nothing,
        Act::Read => Answer::Byte(0xFF),
        Act::ReadBit => Answer::Bit(true),
    }
}
