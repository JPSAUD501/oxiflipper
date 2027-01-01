// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, Ending, Leaves, Nature, News, Part, Refusal, Right, Rights, SerialPort,
    bluetooth::{Address, AddressKind},
    ibutton::Changes,
    nfc::KnownTag,
    rfid::Gaps,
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
    /// What the last key of the person sent, or began to send. It sends nothing else.
    used: Option<Used>,
    /// The card that the app talks to.
    pub tag: KnownTag,
    /// What goes to a blank of 125 kHz, as far as its pieces are here.
    pub gaps: Gaps,
    /// What the key that is held to the device heard last.
    pub key: Changes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Used {
    part: Part,
    is_final: bool,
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
    /// It goes on with what was begun, of any nature. Whether something was is for the driver to know.
    Any,
    /// A signal of this device, which may change without another key.
    Signal(Address, AddressKind),
    /// What nobody can ever take back takes a key each time, and one that says so. The same key may begin it.
    Final,
    /// To send again and again. The key that sent the first of them may ask for it too.
    Keep,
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

    /// Whether it is a piece of something that begins with the last one. A key sends all of them.
    fn goes_on(&self) -> bool {
        false
    }
}

impl Guard {
    pub const fn new(named: Rights, given: Rights) -> Self {
        let (begun, kept) = ([None; PARTS], [false; PARTS]);
        Self {
            named,
            given,
            is_locked: false,
            begun,
            kept,
            talks: 0,
            signal: None,
            used: None,
            tag: KnownTag::NONE,
            gaps: Gaps::NEW,
            key: Changes::NEW,
        }
    }

    /// The person pressed another key.
    pub fn pressed(&mut self) {
        self.used = None;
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

    /// None is that it hangs on what the key does, which takes a while to find out.
    pub fn check(&self, asks: &dyn Rules, press: Option<Press>) -> Option<Result<(), Refusal>> {
        let has = asks.takes(self.named).map_or(Some(Ok(())), |takes| self.has(takes, press))?;
        Some(has.and_then(|()| if asks.is_possible() { Ok(()) } else { Err(Refusal::NotPossible) }))
    }

    fn has(&self, takes: Takes, press: Option<Press>) -> Option<Result<(), Refusal>> {
        let Takes { part, right, nature, needs } = takes;
        let begun = self.begun[part as usize];
        let goes_on = needs == Needs::Begun && begun == Some(nature) || needs == Needs::Any && begun.is_some();
        // To send with a radio or to be a card, what counts is the key. To type takes both.
        let is_let = self.given.has(right) || nature == Nature::Sends && right != Right::Keyboard || goes_on;
        if !(self.named.has(right) && is_let) {
            return Some(Err(Refusal::NotAllowed(Ban::Right(right))));
        }
        if self.is_locked {
            return Some(Err(Refusal::NotAllowed(Ban::Locked)));
        }
        let has_key = match needs {
            Needs::Begun => goes_on,
            Needs::Any => true,
            _ if !self.needs_key(takes) => true,
            _ if !self.is_key_left(takes) => false,
            _ => {
                let press = press?;
                press.sends && (press.commits || needs != Needs::Final)
            }
        };
        Some(if has_key { Ok(()) } else { Err(Refusal::NotAllowed(Ban::Key)) })
    }

    /// Whether it takes a key of its own, after what the ones before it began.
    fn needs_key(&self, Takes { part, nature, needs, .. }: Takes) -> bool {
        let (begun, is_kept) = (self.begun[part as usize], self.kept[part as usize]);
        match needs {
            Needs::Begun | Needs::Any => false,
            Needs::Signal(address, kind) => begun.is_none() || self.signal != Some((address, kind)),
            // One pin more, or another rate, is not a new use.
            Needs::Start if matches!(part, Part::Pins | Part::Spi | Part::Serial | Part::Power) => {
                nature.needs_key() && begun != Some(nature)
            }
            Needs::Start => nature.needs_key() && !(nature == Nature::Sends && is_kept),
            Needs::Final => true,
            Needs::Keep => !is_kept,
        }
    }

    /// A key sends one signal. What an app serves is no signal, and a board may take several parts at once.
    fn is_key_left(&self, Takes { part, nature, needs, .. }: Takes) -> bool {
        let may_go_on = |used: Used| match needs {
            Needs::Keep => used.part == part,
            Needs::Final => used == Used { part, is_final: false },
            _ => false,
        };
        nature != Nature::Sends || self.used.is_none_or(may_go_on)
    }

    /// The driver did it.
    pub fn done(&mut self, asks: &dyn Rules) {
        let Some(takes @ Takes { part, nature, needs, .. }) = asks.takes(self.named).filter(|_| !asks.goes_on()) else {
            return;
        };
        if nature == Nature::Sends && self.needs_key(takes) {
            self.used = Some(Used { part, is_final: needs == Needs::Final });
        }
        if needs == Needs::Keep {
            self.kept[part as usize] = true;
            return;
        }
        if nature.needs_key() && !matches!(needs, Needs::Begun | Needs::Any) {
            self.begun[part as usize] = Some(nature);
        }
        if let Needs::Signal(address, kind) = needs {
            self.signal = Some((address, kind));
        }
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
