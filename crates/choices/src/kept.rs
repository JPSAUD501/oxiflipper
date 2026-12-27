// SPDX-License-Identifier: GPL-3.0-only

//! What is in the store: the settings, and a few things of our own whose names have no group, so that none of them can be
//! a setting. They are one value because what was taken and that it was taken are kept at once or not at all.

use oxiflipper_design::Text;
use oxiflipper_ports::{Store, Unkept};
use oxiflipper_ui::{App, Shell, options::Listed};

use crate::{
    Shared, Which,
    form::{self, HEAD, Number, Part, Record, Value},
};

/// The name of all of it in the store.
pub const NAME: &str = "settings";

/// What the store gets after the person took all settings back. Otherwise the old ones of a card would come again.
pub const AFTER_RESET: &[u8] = &{
    let [a, b, c] = Number::of(OLD).bytes();
    // The number 0.
    [form::FORM, a, b, c, 0xa1, 0]
};

/// No card can have more of those that only the person may change.
const ASKS: usize = 8;
/// A sum has as many bytes as the longest number.
const SUM: usize = 4;
const OLD: &str = "old_settings";
const ASK: &str = "asks";
const OWN: [&str; 4] = [OLD, ASK, Which::ALL[0].key(), Which::ALL[1].key()];

/// A setting with its value: "lock.usb on".
type Ask = Text<ASK_ROOM>;
const ASK_ROOM: usize = 56;

/// The most bytes that all of it can have, on a device with these areas.
pub const fn longest<O: Listed>() -> usize {
    1 + (1 + Which::ALL.len()) * (HEAD + SUM) + ASKS * (HEAD + ASK_ROOM) + form::longest::<O>(&OWN)
}

/// What is of our own.
pub struct Kept {
    /// The files of old settings that were taken over, in short.
    pub old: Option<u32>,
    /// What each file of both firmwares was when both sides were the same, in short.
    shared: [Option<u32>; Which::ALL.len()],
    asks: [Option<Ask>; ASKS],
}

impl Kept {
    const fn new() -> Self {
        Self { old: None, shared: [None; Which::ALL.len()], asks: [const { None }; ASKS] }
    }

    pub fn shared(&self, which: Which) -> Option<u32> {
        self.shared[which as usize]
    }

    pub fn set_shared(&mut self, both: &Shared) {
        self.shared[both.which() as usize] = Some(both.in_short());
    }

    /// It takes the place of an older one about the same setting.
    pub fn ask(&mut self, name: &str, value: &str) {
        let mut ask = Ask::default();
        let is_whole = core::fmt::Write::write_fmt(&mut ask, format_args!("{name} {value}")).is_ok();
        let same = self.asks().position(|(asked, _)| asked == name);
        let place = same.or_else(|| self.asks.iter().position(Option::is_none));
        if let Some(place) = place.filter(|_| is_whole) {
            self.asks[place] = Some(ask);
        }
    }

    pub fn asks(&self) -> impl Iterator<Item = (&str, &str)> {
        self.asks.iter().flatten().filter_map(|ask| ask.as_str().split_once(' '))
    }

    pub fn forget_asks(&mut self) {
        self.asks = [const { None }; ASKS];
    }

    /// Takes what is of our own, and leaves the settings.
    fn take(&mut self, record: Record<'_>) {
        let (number, value) = match record {
            Record::Now(number, value) => (number, value),
            Record::Old(name, value) => {
                let sum = || u32::from_str_radix(value, 16).ok().map(|sum| Value::Number(sum.cast_signed()));
                let value = if name == ASK { Some(Value::Text(value)) } else { sum() };
                let Some(value) = value else { return };
                (Number::of(name), value)
            }
        };
        match value {
            Value::Text(ask) if number == Number::of(ASK) => {
                if let Some((name, value)) = ask.split_once(' ') {
                    self.ask(name, value);
                }
            }
            Value::Number(sum) if number == Number::of(OLD) => self.old = Some(sum.cast_unsigned()),
            Value::Number(sum) => {
                if let Some(which) = Which::ALL.into_iter().find(|which| number == Number::of(which.key())) {
                    self.shared[which as usize] = Some(sum.cast_unsigned());
                }
            }
            _ => {}
        }
    }

    fn write(&self, to: &mut Part<'_>) {
        let old = self.old.map(|old| (OLD, old));
        let shared = Which::ALL.into_iter().filter_map(|which| Some((which.key(), self.shared(which)?)));
        for (name, sum) in old.into_iter().chain(shared) {
            Value::Number(sum.cast_signed()).write(Number::of(name), to);
        }
        for ask in self.asks.iter().flatten() {
            Value::Text(ask.as_str()).write(Number::of(ASK), to);
        }
    }
}

pub fn read(store: &dyn Store) -> Kept {
    let mut kept = Kept::new();
    form::each(store, NAME, &mut |record| kept.take(record));
    kept
}

pub fn bring_back<A: App>(shell: &mut Shell<A>, store: &dyn Store) {
    form::each(store, NAME, &mut |record| form::bring_back(shell, record));
}

/// Keeps all of it.
pub fn keep<A: App>(store: &dyn Store, kept: &Kept, shell: &Shell<A>) -> Result<(), Unkept> {
    let mut given = 0;
    store.keep(NAME, &mut |room| {
        let mut part = Part::new(room, given);
        part.put(&[form::FORM]);
        kept.write(&mut part);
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
