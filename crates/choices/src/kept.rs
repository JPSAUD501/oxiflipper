// SPDX-License-Identifier: GPL-3.0-only

//! What is in the store: the settings, and a few things of our own whose names have no group, so that none of them can be
//! a setting. They are one value because what was taken and that it was taken are kept at once or not at all.

use oxiflipper_design::Text;
use oxiflipper_ports::{CHOSEN, Store, Unkept};
use oxiflipper_ui::{App, Shell, options::Listed};

use crate::{
    Which,
    form::{self, HEAD, Number, Part, Record, Search, Value},
};

/// The name of all of it in the store.
pub const NAME: &str = CHOSEN;

/// What the store gets after the person took all settings back. Otherwise the old ones of a card would come again.
pub const AFTER_RESET: &[u8] = &{
    let [a, b, c] = NUMBERS[OLD].bytes();
    // The number 0.
    [form::FORM, a, b, c, 0xa1, 0]
};

/// A sum has as many bytes as the longest number.
const SUM: usize = 4;
/// The names of what is of our own, each of which has a number. Those of the files of both firmwares come last.
const OWN: [&str; 4] = ["old_settings", "asks", Which::ALL[0].key(), Which::ALL[1].key()];
const OLD: usize = 0;
const ASKS: usize = 1;
const SHARED: usize = 2;
const NUMBERS: [Number; OWN.len()] = [Number::of(OWN[0]), Number::of(OWN[1]), Number::of(OWN[2]), Number::of(OWN[3])];

/// The most bytes that all of it can have, on a device with these areas.
pub const fn longest<O: Listed>() -> usize {
    1 + OWN.len() * (HEAD + SUM) + form::longest::<O>(&OWN)
}

/// How far the person is with what the settings on a card ask them. The card has the rest, so nothing of that is here.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Asks {
    /// Of those that only the person may change, how many they answered for, from the first one that the card has.
    pub answered: u16,
    pub of: Whose,
}

/// Which files ask.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// Those of Momentum. `wins` is whether they count more than what was chosen here.
    Old { wins: bool },
    /// The one of ours that came back from a copy. It always wins, and with these bits of its sum it is not taken for
    /// another one.
    Own(u32),
}

impl Whose {
    const SUM: u32 = 0x1f_ffff;

    pub const fn own(sum: u32) -> Self {
        Self::Own(sum & Self::SUM)
    }

    pub const fn wins(self) -> bool {
        match self {
            Self::Old { wins } => wins,
            Self::Own(_) => true,
        }
    }
}

impl Asks {
    /// There are never more settings than this.
    const ANSWERED: u32 = 0x3ff;

    /// Nothing was asked yet.
    pub const NONE: Self = Self { answered: 0, of: Whose::Old { wins: false } };

    /// A number below zero is about our own file: 21 bits of its sum, and 10 for how many.
    const fn of(number: i32) -> Self {
        if number >= 0 {
            return Self { answered: (number >> 1) as u16, of: Whose::Old { wins: number & 1 == 1 } };
        }
        let bits = number.cast_unsigned();
        Self { answered: (bits & Self::ANSWERED) as u16, of: Whose::own(bits >> 10) }
    }

    const fn number(self) -> i32 {
        match self.of {
            Whose::Old { wins } => (self.answered as i32) << 1 | wins as i32,
            Whose::Own(sum) => (1 << 31 | sum << 10 | self.answered as u32).cast_signed(),
        }
    }
}

const _: () = assert!(form::MOST <= Asks::ANSWERED as usize);

/// What is of our own, by its place in [`OWN`].
pub struct Kept([Option<i32>; OWN.len()]);

impl Kept {
    /// The files of old settings that were taken over, in short.
    pub fn old(&self) -> Option<u32> {
        self.0[OLD].map(i32::cast_unsigned)
    }

    pub fn set_old(&mut self, old: Option<u32>) {
        self.0[OLD] = old.map(u32::cast_signed);
    }

    /// Until all was answered that the files of a card ask.
    pub fn asks(&self) -> Option<Asks> {
        self.0[ASKS].map(Asks::of)
    }

    pub fn set_asks(&mut self, asks: Option<Asks>) {
        self.0[ASKS] = asks.map(Asks::number);
    }

    /// What this file was when both sides were the same, in short.
    pub fn shared(&self, which: Which) -> Option<u32> {
        self.0[SHARED + which as usize].map(i32::cast_unsigned)
    }

    pub const fn set_shared(&mut self, which: Which, both: u32) {
        self.0[SHARED + which as usize] = Some(both.cast_signed());
    }
}

pub fn read(store: &dyn Store) -> Kept {
    let mut kept = Kept([None; OWN.len()]);
    form::each(store, NAME, &mut |Record(name, value)| {
        if let Some(at) = NUMBERS.iter().position(|own| *own == name) {
            kept.0[at] = value.as_number().or(kept.0[at]);
        }
    });
    kept
}

pub fn bring_back<A: App>(shell: &mut Shell<A>, store: &dyn Store) {
    let mut search = Search::new(shell);
    form::each(store, NAME, &mut |Record(number, value)| {
        if !NUMBERS.contains(&number)
            && let Some(known) = search.find(number)
            && let Some(value) = value.say(known.row.kind, &mut Text::default())
        {
            shell.bring_back_known(&known, value);
        }
    });
}

/// Keeps all of it.
pub fn keep<A: App>(store: &dyn Store, kept: &Kept, shell: &Shell<A>) -> Result<(), Unkept> {
    let mut given = 0;
    store.keep(NAME, &mut |room| {
        let mut part = Part::new(room, given);
        part.put(&[form::FORM]);
        for (name, number) in NUMBERS.into_iter().zip(kept.0) {
            if let Some(number) = number {
                Value::number(number, &mut form::Room::default()).write(name, &mut part);
            }
        }
        form::write(shell, &mut part);
        given += part.length;
        part.length
    })
}

/// Many bytes as one number, which is another one when they are. It is FNV-1a.
#[derive(Clone, Copy)]
pub struct Short(u32);

impl Short {
    pub const fn new() -> Self {
        Self(0x811c_9dc5)
    }

    pub const fn add(&mut self, bytes: &[u8]) {
        let mut at = 0;
        while at < bytes.len() {
            self.0 = (self.0 ^ bytes[at] as u32).wrapping_mul(0x0100_0193);
            at += 1;
        }
    }

    pub const fn with(mut self, bytes: &[u8]) -> Self {
        self.add(bytes);
        self
    }

    pub const fn sum(self) -> u32 {
        self.0
    }
}
