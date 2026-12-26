// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{End, STROKES, Stroke, Through, Typed};

/// How long it waits for a computer, in milliseconds. Who forgot that they asked does not get it typed an hour later.
const PATIENCE: u32 = 120_000;

/// A computer that writes down what is typed on it. It is there or not, for each way to get to it.
#[derive(Default)]
pub struct Computer {
    pub has_cable: bool,
    pub has_bluetooth: bool,
    typed: Vec<Stroke>,
}

/// Something that is being typed, one stroke in each tick.
pub struct Work {
    pub through: Through,
    count: u32,
    /// Since when it waits for a computer or for a [`Stroke::Rest`], and how long that rest is.
    since: u32,
    rest: u32,
    /// The strokes that the app gave and nobody typed yet, the next one last.
    waiting: Vec<Stroke>,
    /// The app has no more.
    is_whole: bool,
    done: u32,
    left_out: u32,
    has_begun: bool,
}

/// What a tick did.
pub enum Tick {
    Nothing,
    Typed,
    /// It needs the next ones of the app, from this one on and this many.
    Hungry(u32, usize),
    Over(Typed),
}

impl Computer {
    pub fn typed(&self) -> &[Stroke] {
        &self.typed
    }

    fn is_there(&self, through: Through) -> bool {
        match through {
            Through::Cable => self.has_cable,
            Through::Bluetooth => self.has_bluetooth,
        }
    }
}

/// Whether an American keyboard has it, which is the layout of this computer.
fn has(letter: char) -> bool {
    matches!(letter, ' '..='~' | '\n' | '\t')
}

impl Work {
    pub fn new(through: Through, count: u32, now: u32) -> Self {
        Self {
            through,
            count,
            since: now,
            rest: 0,
            waiting: Vec::new(),
            is_whole: false,
            done: 0,
            left_out: 0,
            has_begun: false,
        }
    }

    /// None while it waits for a computer.
    pub fn percent(&self) -> Option<u8> {
        self.has_begun.then(|| (u64::from(self.done) * 100 / u64::from(self.count.max(1))) as u8)
    }

    pub fn over(&self, end: End) -> Typed {
        Typed { end, count: self.done, left_out: self.left_out }
    }

    /// Fewer than it asked for are the last ones.
    pub fn feed(&mut self, strokes: &[Stroke], asked: usize) {
        self.is_whole = strokes.len() < asked;
        self.waiting = strokes.iter().rev().copied().collect();
    }

    pub fn tick(&mut self, computer: &mut Computer, now: u32) -> Tick {
        if !computer.is_there(self.through) {
            let is_lost = self.has_begun || now.wrapping_sub(self.since) >= PATIENCE;
            return if is_lost { Tick::Over(self.over(End::Lost)) } else { Tick::Nothing };
        }
        if !std::mem::replace(&mut self.has_begun, true) {
            return Tick::Typed;
        }
        if now.wrapping_sub(self.since) < self.rest {
            return Tick::Nothing;
        }
        let Some(stroke) = self.waiting.pop() else {
            let left = self.count - self.done;
            return if self.is_whole || left == 0 {
                Tick::Over(self.over(End::Whole))
            } else {
                Tick::Hungry(self.done, STROKES.min(left as usize))
            };
        };
        self.done += 1;
        (self.since, self.rest) = (now, 0);
        match stroke {
            Stroke::Letter(letter) if !has(letter) => self.left_out += 1,
            Stroke::Rest(time) => self.rest = u32::from(time),
            _ => computer.typed.push(stroke),
        }
        Tick::Typed
    }
}
