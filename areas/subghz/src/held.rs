// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Decoder as _, Pulse};
use oxiflipper_storage::Stamp;
use oxiflipper_subghz::{
    BinRaw, Code, Debounce, Extra, Maker, Name, Pace, Protocol, Radio, Receiver, Secret, Selection, Strength,
};
use oxiflipper_ui::Stays;

use crate::{Found, Heard, Modulation, Repeats, WhenFull, heard::Rows};

/// What was heard, whole, for the work that says, saves or sends it. The screen has the place of each.
#[derive(Stays)]
pub struct Held {
    items: [Option<Item>; Rows::MOST],
    makers: [Option<Name>; Held::MAKERS],
    tunings: [Option<(u32, Modulation)>; Held::TUNINGS],
    /// The bits of the last signal that no protocol knew. There is no room for more than one.
    bits: BinRaw,
    /// Where the last one went, from which the next goes on.
    last: usize,
}

/// A [`Code`] with short numbers in the place of what many of them have.
#[derive(Clone, Copy, Stays)]
struct Item {
    /// None for the bits of an unknown one.
    protocol: Option<Protocol>,
    bits: u16,
    key: u64,
    slim: Slim,
    when: Stamp,
    tuning: u8,
    /// Whether it came from a recording and not from the air.
    is_recorded: bool,
}

/// An [`Extra`] whose maker is a number.
#[derive(Clone, Copy, Stays)]
enum Slim {
    None,
    Pace(Pace),
    Maker(Option<u8>, Option<u32>),
    Seed(Option<u32>),
    Checksum(u8),
    More(u32),
    FirstHalf([u8; 8]),
    Rest([u8; 8]),
    Held(u32),
    Long([u8; 14]),
}

/// One of the things that are held.
pub enum Kept<'a> {
    Code(Code),
    Bits(&'a BinRaw),
}

/// Where and when something is heard.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub frequency: u32,
    pub modulation: Modulation,
    pub strength: Strength,
    pub when: Stamp,
    pub is_recorded: bool,
}

impl Item {
    const fn new(moment: &Moment, tuning: u8) -> Self {
        let Moment { when, is_recorded, .. } = *moment;
        Self { protocol: None, bits: 0, key: 0, slim: Slim::None, when, tuning, is_recorded }
    }

    const fn with(self, code: &Code) -> Self {
        Self { protocol: Some(code.protocol()), bits: code.bits(), key: code.key(), ..self }
    }
}

/// As a call of its own it is written where it goes. Within [`Held::default`] it would be on the stack once more.
#[inline(never)]
fn nothing<T: Copy, const COUNT: usize>() -> [Option<T>; COUNT] {
    [None; COUNT]
}

impl Default for Held {
    fn default() -> Self {
        Self {
            items: nothing(),
            makers: nothing(),
            tunings: nothing(),
            bits: BinRaw::EMPTY,
            last: 0,
        }
    }
}

impl Held {
    const MAKERS: usize = 8;
    const TUNINGS: usize = 16;

    pub fn get(&self, at: u8) -> Option<(Kept<'_>, Radio, Stamp)> {
        let item = self.items.get(usize::from(at))?.as_ref()?;
        let (frequency, modulation) = (*self.tunings.get(usize::from(item.tuning))?)?;
        let radio = Radio { frequency, preset: modulation.preset(), position: None };
        let kept = match item.protocol {
            None => Kept::Bits(&self.bits),
            Some(_) => Kept::Code(self.code(at.into())?),
        };
        Some((kept, radio, item.when))
    }

    /// The counter of a remote that was sent from here goes on from where it is now.
    pub fn change(&mut self, at: u8, code: &Code) {
        let slim = self.slim(code.extra());
        if let Some(Some(item)) = self.items.get_mut(usize::from(at)) {
            *item = Item { slim, ..item.with(code) };
        }
    }

    /// Finds a place for a code, or the one that it has already. `found` gets at most two things: which old one went for
    /// it, and what it is.
    pub fn keep(
        &mut self,
        code: &Code,
        moment: &Moment,
        repeats: Repeats,
        when_full: WhenFull,
        found: &mut dyn FnMut(Found),
    ) -> Option<u8> {
        let serial = serial(code);
        let same = (0..Rows::MOST).find(|at| {
            repeats == Repeats::OneRow
                && self.items[*at].is_some_and(|item| item.is_recorded == moment.is_recorded)
                && self.code(*at).is_some_and(|other| is_same_remote(&other, code))
        });
        let Some(at) = same.or_else(|| self.place(when_full, found)) else {
            found(Found::Full);
            return None;
        };
        let Some(tuning) = self.tuning(moment) else {
            found(Found::Full);
            return None;
        };
        let slim = self.slim(code.extra());
        self.items[at] = Some(Item { slim, ..Item::new(moment, tuning).with(code) });
        self.last = at;
        found(Found::Heard(Heard {
            at: at as u8,
            protocol: Some(code.protocol()),
            tail: serial.map_or(code.key(), |(serial, _)| serial) as u16,
            maker: code.maker().name.filter(|name| *name != Name::UNKNOWN),
            strength: moment.strength,
            is_again: same.is_some(),
        }));
        Some(at as u8)
    }

    /// The bits that a [`BinRawFinder`](oxiflipper_subghz::BinRawFinder) finds go here. Those of the one before are gone
    /// with that, so tell [`Held::keep_bits`] in any case.
    pub const fn bits(&mut self) -> &mut BinRaw {
        &mut self.bits
    }

    /// There are new bits, in the place of those before.
    pub fn keep_bits(&mut self, moment: &Moment, when_full: WhenFull, found: &mut dyn FnMut(Found)) {
        let before = self.items.iter().position(|item| item.is_some_and(|item| item.protocol.is_none()));
        if let Some(before) = before {
            self.items[before] = None;
            found(Found::Forgotten(before as u8));
        }
        let place = self.place(when_full, found);
        let Some((at, tuning)) = place.zip(self.tuning(moment)) else { return found(Found::Full) };
        self.items[at] = Some(Item::new(moment, tuning));
        self.last = at;
        let bytes = self.bits.blocks().next().map_or(&[][..], |(_, bytes)| bytes);
        found(Found::Heard(Heard {
            at: at as u8,
            protocol: None,
            tail: bytes.iter().take(2).fold(0, |tail, byte| tail << 8 | u16::from(*byte)),
            maker: None,
            strength: moment.strength,
            is_again: false,
        }));
    }

    /// Another look into a recording begins.
    pub fn forget_recorded(&mut self) {
        self.items.iter_mut().for_each(|item| *item = item.filter(|item| !item.is_recorded));
    }

    /// The next free place, or that of the oldest one.
    fn place(&mut self, when_full: WhenFull, found: &mut dyn FnMut(Found)) -> Option<usize> {
        let count = self.items.len();
        let free = (1..=count).map(|step| (self.last + step) % count).find(|at| self.items[*at].is_none());
        free.or_else(|| {
            let oldest = (self.last + 1) % count;
            (when_full == WhenFull::RemoveOld).then(|| {
                self.items[oldest] = None;
                found(Found::Forgotten(oldest as u8));
                oldest
            })
        })
    }

    fn code(&self, at: usize) -> Option<Code> {
        let item = self.items.get(at)?.as_ref()?;
        Some(Code::new(item.protocol?, item.bits, item.key)?.with(self.extra(item.slim)))
    }

    fn tuning(&mut self, moment: &Moment) -> Option<u8> {
        let tuning = Some((moment.frequency, moment.modulation));
        let is_used =
            |at: usize, items: &[Option<Item>]| items.iter().flatten().any(|item| usize::from(item.tuning) == at);
        let known = self.tunings.iter().position(|other| *other == tuning);
        let at = known.or_else(|| (0..Self::TUNINGS).find(|at| !is_used(*at, &self.items)))?;
        self.tunings[at] = tuning;
        Some(at as u8)
    }

    fn slim(&mut self, extra: &Extra) -> Slim {
        match *extra {
            Extra::None => Slim::None,
            Extra::Pace(pace) => Slim::Pace(pace),
            Extra::Maker(Maker { name, seed }) => {
                let place = |name| self.makers.iter().position(|other| other.is_none_or(|other| other == name));
                let at = name.and_then(|name| place(name).map(|at| (at, name)));
                if let Some((at, name)) = at {
                    self.makers[at] = Some(name);
                }
                // Without room for the name, it is looked for again when somebody wants to know.
                Slim::Maker(at.map(|(at, _)| at as u8), seed)
            }
            Extra::Seed(seed) => Slim::Seed(seed),
            Extra::Checksum(checksum) => Slim::Checksum(checksum),
            Extra::More(more) => Slim::More(more),
            Extra::FirstHalf(half) => Slim::FirstHalf(half.to_le_bytes()),
            Extra::Rest(rest) => Slim::Rest(rest.to_le_bytes()),
            Extra::Held(held) => Slim::Held(held),
            Extra::Long(long) => Slim::Long(long),
        }
    }

    fn extra(&self, slim: Slim) -> Extra {
        match slim {
            Slim::None => Extra::None,
            Slim::Pace(pace) => Extra::Pace(pace),
            Slim::Maker(at, seed) => {
                let name = at.and_then(|at| self.makers.get(usize::from(at)).copied().flatten());
                Extra::Maker(Maker { name, seed })
            }
            Slim::Seed(seed) => Extra::Seed(seed),
            Slim::Checksum(checksum) => Extra::Checksum(checksum),
            Slim::More(more) => Extra::More(more),
            Slim::FirstHalf(half) => Extra::FirstHalf(u64::from_le_bytes(half)),
            Slim::Rest(rest) => Extra::Rest(u64::from_le_bytes(rest)),
            Slim::Held(held) => Extra::Held(held),
            Slim::Long(long) => Extra::Long(long),
        }
    }
}

/// The part of a rolling code that stays, and its button.
fn serial(code: &Code) -> Option<(u64, u8)> {
    let remote = code.remote(&Secret::None).filter(|_| code.protocol().is_rolling())?;
    Some((remote.serial, remote.button))
}

/// A rolling code is another one with each press, and still the same remote.
fn is_same_remote(one: &Code, other: &Code) -> bool {
    let is_alike = || one.protocol() == other.protocol() && serial(one).is_some() && serial(one) == serial(other);
    one.is_same(other) || is_alike()
}

/// Some remotes also count how often they said it, so no two of their codes are the same.
fn is_same_press(one: &Code, other: &Code) -> bool {
    let counted = |code: &Code| code.remote(&Secret::None).filter(|remote| remote.counter.is_some());
    one.is_same(other) || one.protocol() == other.protocol() && counted(one).is_some() && counted(one) == counted(other)
}

/// Turns pulses into codes, and says each press once.
pub struct Hearing {
    debounce: Debounce,
    receiver: Receiver,
    /// The last codes, and when each came again, in milliseconds.
    recent: [Option<(Code, u64)>; Hearing::RECENT],
    next: usize,
}

impl Hearing {
    /// So that two remotes at once do not fill the list by turns.
    const RECENT: usize = 8;
    /// In milliseconds. A remote that is held says the same again in less (Read, `subghz_history.c`).
    const HELD: u64 = 600;

    pub fn new(selection: Selection) -> Self {
        Self {
            debounce: Debounce::default(),
            receiver: Receiver::new(selection),
            recent: [None; Self::RECENT],
            next: 0,
        }
    }

    pub fn hear(&mut self, pulse: Pulse, now: u64) -> Option<Code> {
        let pulse = self.debounce.feed(pulse)?;
        let code = self.receiver.feed(pulse)?;
        self.is_new(&code, now).then_some(code)
    }

    /// Nothing came for [`SILENCE`](oxiflipper_subghz::SILENCE).
    pub fn silence(&mut self, now: u64) -> Option<Code> {
        let last = self.debounce.silence().and_then(|pulse| self.receiver.feed(pulse));
        let code = last.or(self.receiver.silence())?;
        self.is_new(&code, now).then_some(code)
    }

    /// Some of it was lost, or the radio is somewhere else now.
    pub fn reset(&mut self) {
        self.debounce = Debounce::default();
        self.receiver.reset();
    }

    fn is_new(&mut self, code: &Code, now: u64) -> bool {
        let known = self.recent.iter_mut().flatten().find(|(other, _)| is_same_press(other, code));
        if let Some((_, last)) = known {
            let is_held = now.saturating_sub(*last) < Self::HELD;
            *last = now;
            return !is_held;
        }
        self.recent[self.next] = Some((*code, now));
        self.next = (self.next + 1) % Self::RECENT;
        true
    }
}
