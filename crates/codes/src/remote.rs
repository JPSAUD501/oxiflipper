// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::{Code, Protocol};

/// What a code says, as numbers that can be changed to make another one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Remote {
    /// Zero for the code of a FAAC master remote, which does not say it.
    pub serial: u64,
    /// As the protocol has it. What teaches a receiver can be a number that no real button has.
    pub button: u8,
    /// None when the code does not count, or nobody can read how far it is.
    pub counter: Option<u32>,
}

/// A key of the Flipper, while the picture of a remote is on the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Key {
    /// The button that was saved.
    Ok,
    Up,
    Down,
    Left,
    Right,
}

/// One time that a person sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Press {
    pub key: Key,
    pub step: Step,
    /// How the counter of this one remote moves, from its file. Zero is what [`step`](Self::step) says, and each
    /// protocol has some others.
    pub mode: u32,
}

/// How far the counter moves each time, for all remotes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Step {
    By(i32),
    /// The last two numbers before the counter is over, and the first two after it. Some receivers follow a remote
    /// through that however far it was.
    AroundZero,
}

/// What a press sends, and what it leaves behind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sending {
    /// For the screen.
    pub sent: Code,
    /// What the file has to say from now on: the button that was saved, and the counter that was just sent.
    pub kept: Code,
}

/// A remote that did not exist before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct New {
    pub protocol: Protocol,
    pub bits: u16,
    pub remote: Remote,
    pub seed: Option<u32>,
}

/// Why there is nothing to send.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// Its files are only to look at, or nobody knows how to make one.
    CannotBeSent,
    /// The remote has no such button, or no other one can be made up.
    NoSuchButton,
    /// Only the same code can be sent again, because no key on the card belongs to this remote.
    NoMaker,
    NoSeed,
    /// The table of this protocol is not on the card.
    NoTable,
}

impl Press {
    /// What a new Flipper does.
    pub const fn of(key: Key) -> Self {
        Self { key, step: Step::By(1), mode: 0 }
    }
}
