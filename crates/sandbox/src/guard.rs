// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, Ending, Leaves, Nature, News, Part, Refusal, Right, Rights, SerialPort,
    bluetooth::{Address, AddressKind},
};

/// Decides what an app may do with the hardware. The app is on the other side of the wall, so nothing that it says about
/// its rights or its keys counts, only what the firmware saw itself. The bench of `stage` has the same rules, for the tests
/// of the apps.
pub(crate) struct Guard {
    /// Those that the app names, and those of them that the person gave.
    named: Rights,
    given: Rights,
    is_locked: bool,
    /// What a key began, at the place of its [`Part`]. The app may change it without another one.
    begun: [Option<Nature>; PARTS],
    /// Those with which it may send again and again, at the same places.
    kept: [bool; PARTS],
    /// The serial ports on which the app may talk, by their channel.
    talks: u8,
    /// The device that the signal of [`Part::Beacon`] is from.
    signal: Option<(Address, AddressKind)>,
}

/// One more than the last [`Part`].
const PARTS: usize = Part::Session as usize + 1;

/// What an app needs for something.
#[derive(Clone, Copy)]
pub(crate) struct Takes {
    pub part: Part,
    pub right: Right,
    pub nature: Nature,
    pub needs: Needs,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Needs {
    /// It begins, with a key when its [`Nature`] takes one.
    Start,
    /// It goes on with what a key began, of the same nature.
    Begun,
    /// A signal of this device, which may change without another key.
    Signal(Address, AddressKind),
    /// What nobody can ever take back takes a key each time, and one that says so.
    Final,
}

/// What the key does on the picture that the app is just told of. Without a key it does nothing.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Press {
    pub sends: bool,
    /// It cannot be taken back.
    pub commits: bool,
}

/// What has rules.
pub(crate) trait Rules {
    /// `named` are the rights that the app names. None is that it is always right, as to let go.
    fn takes(&self, named: Rights) -> Option<Takes>;

    /// Whether the hardware can do it, whoever has it. The kit never asks for anything else, but an app is not bound to it.
    fn is_possible(&self) -> bool;
}

impl Guard {
    pub const fn new(named: Rights, given: Rights) -> Self {
        Self { named, given, is_locked: false, begun: [None; PARTS], kept: [false; PARTS], talks: 0, signal: None }
    }

    pub fn lock(&mut self, is_locked: bool) {
        self.is_locked = is_locked;
        if is_locked {
            self.leaves(Leaves::Lock);
        }
    }

    pub fn leaves(&mut self, how: Leaves) {
        self.begun.iter_mut().for_each(|begun| *begun = begun.filter(|nature| !nature.ends_with(how)));
        if Nature::Sends.ends_with(how) {
            self.kept = [false; PARTS];
        }
        if self.begun[Part::Serial as usize].is_none() {
            self.talks = 0;
        }
    }

    /// The app may do nothing with any of it.
    pub fn close(&mut self) {
        *self = Self::new(Rights::NONE, Rights::NONE);
    }

    /// The app ends all of it.
    pub fn stop(&mut self, part: Part) {
        self.kept[part as usize] = false;
        self.end(part);
    }

    fn end(&mut self, part: Part) {
        self.begun[part as usize] = None;
        if part == Part::Serial {
            self.talks = 0;
        }
    }

    pub fn told(&mut self, news: &News<'_>) {
        match news {
            News::Ended(part, Ending::Stopped) | News::Lost(part, _) => self.stop(*part),
            News::Ended(part, _) => self.end(*part),
            _ => {}
        }
    }

    pub fn check(&self, asks: &impl Rules, press: impl FnOnce() -> Press) -> Result<(), Refusal> {
        if let Some(takes) = asks.takes(self.named) {
            self.has(takes, press)?;
        }
        if asks.is_possible() { Ok(()) } else { Err(Refusal::NotPossible) }
    }

    fn has(&self, takes: Takes, press: impl FnOnce() -> Press) -> Result<(), Refusal> {
        let Takes { part, right, nature, needs } = takes;
        let begun = self.begun[part as usize];
        let goes_on = needs == Needs::Begun && begun == Some(nature);
        // To send with a radio or to be a card, what counts is the key. To type takes both.
        let is_let = self.given.has(right) || nature == Nature::Sends && right != Right::Keyboard || goes_on;
        if !(self.named.has(right) && is_let) {
            return Err(Refusal::NotAllowed(Ban::Right(right)));
        }
        if self.is_locked {
            return Err(Refusal::NotAllowed(Ban::Locked));
        }
        let has_key = match needs {
            Needs::Begun => goes_on,
            Needs::Signal(address, kind) if begun.is_some() && self.signal == Some((address, kind)) => true,
            // One pin more, or another rate, is not a new use.
            Needs::Start if matches!(part, Part::Pins | Part::Spi | Part::Serial | Part::Power) => {
                begun == Some(nature) || !nature.needs_key() || press().sends
            }
            Needs::Start if nature == Nature::Sends && self.kept[part as usize] => true,
            Needs::Final => {
                let press = press();
                press.sends && press.commits
            }
            Needs::Start | Needs::Signal(..) => !nature.needs_key() || press().sends,
        };
        if has_key { Ok(()) } else { Err(Refusal::NotAllowed(Ban::Key)) }
    }

    /// The driver did it.
    pub fn done(&mut self, asks: &impl Rules) {
        let Some(Takes { part, nature, needs, .. }) = asks.takes(self.named) else { return };
        if nature.needs_key() && needs != Needs::Begun {
            self.begun[part as usize] = Some(nature);
        }
        if let Needs::Signal(address, kind) = needs {
            self.signal = Some((address, kind));
        }
    }

    /// The app may send with this part from now on, without a key for each time.
    pub fn keep(&mut self, part: Part) {
        self.kept[part as usize] = true;
    }

    /// Whether the app may talk on this port from now on. Without any, nothing goes on there that a key began.
    pub fn port(&mut self, port: SerialPort, talks: bool) {
        let bit = 1 << port.channel();
        self.talks = if talks { self.talks | bit } else { self.talks & !bit };
        if self.talks == 0 {
            self.end(Part::Serial);
        }
    }
}
