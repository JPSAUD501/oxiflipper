// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Touch};

/// How far a key that stays down goes each time, where there is a long way to go.
const FAR: i64 = 5;
const LONG: u16 = 20;

/// What a touch does with the option that is selected.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turned {
    /// The next one, and after the last one the first.
    Next,
    Up,
    Down,
    /// While the key stays down.
    FarUp,
    FarDown,
}

impl Turned {
    pub(crate) const fn new(touch: Touch, is_ok: bool) -> Option<Self> {
        match touch {
            _ if is_ok => Some(Self::Next),
            Touch::Press(Key::Right) => Some(Self::Up),
            Touch::Press(Key::Left) => Some(Self::Down),
            Touch::Repeat(Key::Right) => Some(Self::FarUp),
            Touch::Repeat(Key::Left) => Some(Self::FarDown),
            _ => None,
        }
    }
}

/// A whole number that a person chooses, and what it can be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Amount {
    now: u16,
    least: u16,
    most: u16,
}

impl Amount {
    pub const fn new(now: u16, least: u16, most: u16) -> Self {
        assert!(least <= now && now <= most, "it cannot be that much");
        Self { now, least, most }
    }

    pub const fn get(self) -> u16 {
        self.now
    }

    /// The closest that it can be.
    pub fn set(&mut self, to: i64) {
        self.now = to.clamp(self.least.into(), self.most.into()) as u16;
    }

    pub fn turn(&mut self, turned: Turned) {
        let far = if self.most - self.least > LONG { FAR } else { 1 };
        let by = match turned {
            Turned::Next if self.now == self.most => return self.now = self.least,
            Turned::Next | Turned::Up => 1,
            Turned::Down => -1,
            Turned::FarUp => far,
            Turned::FarDown => -far,
        };
        self.set(i64::from(self.now) + by);
    }
}
