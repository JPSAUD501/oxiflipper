// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use crate::{Code, Extra, Fact, Maker, Protocol, Secret, Sender, protocols};

/// What a code says, as numbers that can be changed to make another one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
#[derive(Clone, Copy, Debug)]
pub struct Sending {
    /// For the screen.
    pub sent: Code,
    /// What the file has to say from now on: the button that was saved, and the counter that was just sent.
    pub kept: Code,
    pub sender: Sender,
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

impl Code {
    /// What the code says about its remote, one thing after the other.
    pub fn facts(&self, secret: &Secret, mut tell: impl FnMut(Fact)) {
        protocols::facts(self, secret, &mut tell);
    }

    /// None when the protocol has no such parts.
    pub fn remote(&self, secret: &Secret) -> Option<Remote> {
        protocols::remote(self, secret)
    }

    /// The same remote with another button, counter or serial.
    pub fn with_remote(&self, remote: &Remote, secret: &Secret) -> Result<Self, Refused> {
        protocols::make(self, remote, secret)
    }

    /// Which button a key of the Flipper stands for. None when that key does nothing.
    pub fn button(&self, key: Key, secret: &Secret) -> Option<u8> {
        let remote = self.remote(secret)?;
        if key == Key::Ok {
            return Some(remote.button);
        }
        let button = protocols::button(self.protocol(), remote.button, key, secret)?;
        // Some remotes have fewer buttons than others of the same protocol.
        let is_there = self.with_remote(&Remote { button, ..remote }, secret).err() != Some(Refused::NoSuchButton);
        is_there.then_some(button)
    }

    pub fn press(&self, press: &Press, secret: &Secret) -> Result<Sending, Refused> {
        let (sent, kept) = self.next(press, secret)?;
        let sender = Sender::new(&sent, secret)?;
        Ok(Sending { sent: protocols::after(&sent), kept: protocols::after(&kept), sender })
    }

    fn next(&self, press: &Press, secret: &Secret) -> Result<(Self, Self), Refused> {
        let Some(remote) = self.remote(secret) else {
            return if press.key == Key::Ok { Ok((*self, *self)) } else { Err(Refused::NoSuchButton) };
        };
        let button = self.button(press.key, secret).ok_or(Refused::NoSuchButton)?;
        let is_same = button == remote.button;
        match remote.counter {
            Some(counter) if !protocols::keeps_counter(self.protocol(), button, press.key, secret) => {
                let next = Remote { counter: Some(protocols::count(self.protocol(), counter, press)), ..remote };
                let kept = self.with_remote(&next, secret)?;
                let sent = if is_same { kept } else { self.with_remote(&Remote { button, ..next }, secret)? };
                Ok((sent, kept))
            }
            // Nothing moves, so what was saved stays as it is.
            _ if is_same => Ok((*self, *self)),
            _ => Ok((self.with_remote(&Remote { button, ..remote }, secret)?, *self)),
        }
    }
}

impl New {
    pub fn code(&self, secret: &Secret) -> Result<Code, Refused> {
        let blank = protocols::blank(self.protocol, self.bits).ok_or(Refused::CannotBeSent)?;
        let extra = match (blank.extra(), secret) {
            (Extra::Maker(_), Secret::Maker(owner)) => {
                Extra::Maker(Maker { name: Some(*owner.name()), seed: self.seed })
            }
            (Extra::Seed(_), _) => Extra::Seed(self.seed),
            (extra, _) => *extra,
        };
        blank.with(extra).with_remote(&self.remote, secret)
    }
}

/// The next number of a counter of 16 bits.
pub(crate) fn next(counter: u32, step: Step) -> u32 {
    next_up_to(0xFFFF, counter, step)
}

/// The next number of a counter that ends with this one. Past either end it starts again at zero, as upstream has it.
pub(crate) fn next_up_to(last: u32, counter: u32, step: Step) -> u32 {
    let next = match step {
        Step::By(step) => counter.wrapping_add_signed(step),
        Step::AroundZero if (1..last - 1).contains(&counter) => last - 1,
        Step::AroundZero => counter + 1,
    };
    if next > last { 0 } else { next }
}

/// From one of these numbers to the next, and from any other to the first.
pub(crate) fn around<const COUNT: usize>(counter: u32, numbers: [u32; COUNT]) -> u32 {
    let after = numbers.iter().skip_while(|number| **number != counter).nth(1);
    *after.unwrap_or(&numbers[0])
}
