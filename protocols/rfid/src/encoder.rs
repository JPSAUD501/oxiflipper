// SPDX-License-Identifier: GPL-3.0-only

use core::iter::from_fn;

use oxiflipper_signal::{Level, Pulse};

use crate::code::{Code, Line};
use crate::{CYCLE, Card, Protocol, Waves, waves};

/// What a card sends, again and again without an end. High is when it loads the field.
///
/// A card counts the waves of the field that the reader makes, and knows no other clock. So every pulse is a whole
/// number of [`CYCLE`]s, and whoever plays them against a reader counts its waves and not the time.
#[derive(Clone, Copy, Debug)]
pub struct Encoder {
    steps: Steps,
    /// The step that did not go on at the level of those before it.
    next: Step,
}

/// A level, and for how many cycles.
type Step = (Level, u32);

#[derive(Clone, Copy, Debug)]
struct Steps {
    code: Code,
    round: u8,
    line: Line,
    has_terminator: bool,
    at: u8,
    state: State,
}

/// Where in a bit the card is. What the numbers count depends on the line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct State {
    is_second: bool,
    /// The level for a biphase code, the phase for one that turns it.
    level: Level,
    /// How far the bit is, for the codes that are made of waves.
    passed: u8,
}

impl Card {
    /// What this card sends.
    pub fn encoder(&self) -> Encoder {
        let mut steps = self.steps();
        let next = steps.step();
        Encoder { steps, next }
    }

    /// What it sends until all of it comes again, as it does when this is over: one round, or a few where a wave reaches
    /// from one round into the next.
    pub fn waves(&self) -> impl Iterator<Item = Waves> {
        /// By then it is in the rounds that come again, because a wave is no longer than this many cycles.
        const SETTLED: u8 = 10;

        let mut steps = self.steps();
        if let Line::Fsk { .. } = steps.line {
            (0..SETTLED).for_each(|_| while !steps.next_round().1 {});
        }
        let start = steps.state;
        let mut is_over = false;
        waves(from_fn(move || {
            if is_over {
                return None;
            }
            let ((level, length), is_round) = steps.next_round();
            is_over = is_round && steps.state == start;
            Some(Pulse::new(level, length * CYCLE))
        }))
    }

    fn steps(&self) -> Steps {
        let shape = self.protocol().shape();
        let code = self.code();
        let state = State { is_second: false, level: Level::High, passed: 0 };
        let has_terminator = self.protocol() == Protocol::InstaFob;
        Steps { code, round: self.round(), line: shape.line, has_terminator, at: 0, state }
    }

    /// How many bits it sends before the first one comes again.
    pub(crate) fn round(&self) -> u8 {
        // The only one whose length is not always the same: the smaller fobs of Securakey stop where they have no more.
        let is_short = self.protocol() == Protocol::RadioKey && self.code().get(11, 2) == 0;
        if is_short { 64 } else { self.protocol().shape().round }
    }
}

impl Iterator for Encoder {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let (level, mut length) = self.next;
        loop {
            self.next = self.steps.step();
            if self.next.0 != level {
                return Some(Pulse::new(level, length * CYCLE));
            }
            length += self.next.1;
        }
    }
}

impl Steps {
    fn bit(&self) -> bool {
        self.code.is_set(self.at.into())
    }

    fn advance(&mut self) {
        self.at += 1;
        if self.at >= self.round {
            self.at = 0;
        }
    }

    /// The next step, and whether the first bit is the next one after it.
    fn next_round(&mut self) -> (Step, bool) {
        let before = self.at;
        let step = self.step();
        (step, before > 0 && self.at == 0)
    }

    fn step(&mut self) -> Step {
        match self.line {
            Line::Manchester { .. } if self.at >= self.round => self.terminator(),
            Line::Manchester { half } => {
                let first = if self.bit() { Level::High } else { Level::Low };
                let level = if self.state.is_second { !first } else { first };
                if self.state.is_second {
                    self.at += 1;
                    if self.at >= self.round && !self.has_terminator {
                        self.at = 0;
                    }
                }
                self.state.is_second = !self.state.is_second;
                (level, half.into())
            }
            Line::Biphase { half, split } => {
                let level = self.state.level;
                self.state.level = !level;
                if self.bit() == split {
                    if self.state.is_second {
                        self.advance();
                    }
                    self.state.is_second = !self.state.is_second;
                    (level, half.into())
                } else {
                    self.advance();
                    (level, 2 * u32::from(half))
                }
            }
            Line::Fsk { bit } => {
                let half = if self.bit() { 5 } else { 4 };
                if self.state.is_second {
                    self.state.passed += 2 * half;
                    // The rest of a wave that reaches into the next bit is time that the next bit has less.
                    if self.state.passed > bit {
                        self.state.passed -= bit;
                        self.advance();
                    }
                }
                self.state.is_second = !self.state.is_second;
                (if self.state.is_second { Level::High } else { Level::Low }, half.into())
            }
            Line::Psk => {
                let level = if self.state.is_second { !self.state.level } else { self.state.level };
                if self.state.is_second {
                    self.state.passed += 1;
                    if self.state.passed == WAVES {
                        self.state.passed = 0;
                        let before = if self.at == 0 { self.round } else { self.at } - 1;
                        if self.bit() != self.code.is_set(before.into()) {
                            self.state.level = !self.state.level;
                        }
                        self.advance();
                    }
                }
                self.state.is_second = !self.state.is_second;
                (level, 1)
            }
            Line::Direct { bit } => {
                let level = if self.bit() { Level::High } else { Level::Low };
                self.advance();
                (level, bit.into())
            }
        }
    }

    /// The pulses with which a T5577 says that its code starts again. They fit no bits. These were seen by the author of
    /// upstream's InstaFob with a Proxmark3.
    fn terminator(&mut self) -> Step {
        const STEPS: [Step; 5] =
            [(Level::High, 16), (Level::Low, 16), (Level::High, 50), (Level::Low, 16), (Level::High, 32)];
        let index = self.at - self.round;
        self.at = if usize::from(index) + 1 == STEPS.len() { 0 } else { self.at + 1 };
        STEPS[usize::from(index)]
    }
}

/// How many waves a bit has where the phase tells it. Upstream sends sixteen of them before it looks at the first bit.
const WAVES: u8 = 16;
