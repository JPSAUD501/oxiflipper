// SPDX-License-Identifier: GPL-3.0-only

//! The gauge of the battery. The datasheet is wrong about how to write to it, so the order and the waits are upstream's,
//! from `lib/drivers/bq27220.c`.

use core::fmt;

use embassy_time::{Duration, Instant};
use oxiflipper_parts::{
    charger::State,
    gauge::{
        ADDRESS, Access, BATTERY, CHARGE, CONTROL, CURRENT, DATA, FITS, FLAGS, Flags, Gauging, HEALTH, LEFT, NEVER,
        NUMBER, OPERATION, Operation, SELECT, TEMPERATURE, UNTIL_EMPTY, UNTIL_FULL, VOLTAGE, celsius, is_first_battery,
        order,
    },
};
use oxiflipper_services::{battery::Reading, log::Level};

use crate::{
    bus::{Bus, Error, Step},
    log,
};

pub enum Fault {
    Bus(Error),
    /// Something else answers at its address.
    IsNot(u16),
    /// It did not get there in time.
    Late(Goal),
    /// It has other values than the ones it was just given.
    Forgot,
}

/// For the log.
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bus(why) => fmt::Debug::fmt(why, f),
            Self::IsNot(number) => write!(f, "{number:#06x} is there in its place"),
            Self::Late(goal) => write!(f, "it is not {} in time", goal.word()),
            Self::Forgot => f.write_str("it does not keep what it is given"),
        }
    }
}

/// Where it has to get to before it hears more.
#[derive(Clone, Copy)]
pub enum Goal {
    Unsealed,
    Open,
    Started,
    Updating,
    Updated,
    Sealed,
}

impl Goal {
    const fn word(self) -> &'static str {
        match self {
            Self::Unsealed => "unsealed",
            Self::Open => "open",
            Self::Started => "started",
            Self::Updating => "ready to learn",
            Self::Updated => "done with learning",
            Self::Sealed => "sealed",
        }
    }

    /// How long it may take, in milliseconds.
    const fn time(self) -> u64 {
        match self {
            Self::Unsealed | Self::Open | Self::Sealed => 20,
            Self::Started => 4000,
            Self::Updating | Self::Updated => 2000,
        }
    }

    fn is_there(self, now: Operation) -> bool {
        match self {
            Self::Unsealed => now.access() == Some(Access::Unsealed),
            Self::Open => now.access() == Some(Access::Full),
            Self::Started => now.has_started(),
            Self::Updating => now.is_updating(),
            Self::Updated => !now.is_updating(),
            Self::Sealed => now.access() == Some(Access::Sealed),
        }
    }
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        Self::Bus(error)
    }
}

/// What it knows of the battery, for [`read`].
pub const WHAT: [u8; 10] = [CHARGE, HEALTH, VOLTAGE, CURRENT, TEMPERATURE, LEFT, FITS, UNTIL_EMPTY, UNTIL_FULL, FLAGS];

/// What that says, together with what the charger just said.
pub fn read(words: [u16; WHAT.len()], charger: State) -> Reading {
    let [level, health, millivolts, current, temperature, left, fits, until_empty, until_full, flags] = words;
    let milliamperes = current.cast_signed();
    Reading {
        level: level.min(100) as u8,
        health: health.min(100) as u8,
        millivolts,
        milliamperes,
        temperature: celsius(temperature),
        left,
        fits,
        minutes: Some(if milliamperes > 0 { until_full } else { until_empty }).filter(|minutes| *minutes != NEVER),
        is_empty: Flags(flags).is_empty(),
        charger,
    }
}

/// What these registers have.
pub async fn words<const COUNT: usize>(bus: &Bus, registers: [u8; COUNT]) -> Result<[u16; COUNT], Error> {
    let mut words = [[0; 2]; COUNT];
    bus.run(ADDRESS, &[Step::Words(&registers)], words.as_flattened_mut()).await?;
    Ok(words.map(u16::from_le_bytes))
}

/// How long it takes to have an answer ready. Upstream gives it 1 ms, and a wait of that can be a little less.
const ANSWER: Step<'static> = Step::Wait(2);
const DATA_NOW: Step<'static> = Step::Read(DATA, 2);
const NOW: Step<'static> = Step::Read(OPERATION, 2);

const fn order(order: u16) -> [u8; 3] {
    let [low, high] = order.to_le_bytes();
    [CONTROL, low, high]
}

/// An order with an answer.
const fn ask<'s>(order: &'s [u8; 3]) -> [Step<'s>; 3] {
    [Step::Write(order), ANSWER, DATA_NOW]
}

const fn open<'s>([first, second]: [&'s [u8; 3]; 2]) -> [Step<'s>; 4] {
    [Step::Write(first), Step::Wait(5), Step::Write(second), Step::Wait(5)]
}

const WHO: [Step<'static>; 3] = ask(&order(order::NUMBER));
const HOW: [Step<'static>; 3] = ask(&order(order::GAUGING));
const UNSEAL: [Step<'static>; 4] = open([&order(order::UNSEAL[0]), &order(order::UNSEAL[1])]);
const OPEN_ALL: [Step<'static>; 4] = open([&order(order::OPEN_ALL[0]), &order(order::OPEN_ALL[1])]);
const SEAL: [Step<'static>; 1] = [Step::Write(&order(order::SEAL))];
/// With time to forget that it had started before.
const RESET: [Step<'static>; 2] = [Step::Write(&order(order::RESET)), Step::Wait(10)];
const BEGIN_UPDATE: [Step<'static>; 1] =
    [Step::Write(&[SELECT, order::BEGIN_UPDATE.to_le_bytes()[0], order::BEGIN_UPDATE.to_le_bytes()[1]])];
/// What it says right after this makes no sense.
const END_UPDATE: [Step<'static>; 2] = [Step::Write(&order(order::END_UPDATE)), Step::Wait(2_000)];

/// On its way to know the battery, with what it is told there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Number,
    Access,
    Unseal,
    /// Whether it did all that it does first.
    Started,
    Battery,
    /// It says each value that it has.
    Has,
    /// From here on it learns. It starts again first, and takes all the values or none: with only some of them, it takes
    /// forever to go on.
    Reset,
    OpenAll,
    BeginUpdate,
    /// It hears each value.
    Hears,
    EndUpdate,
    Gauging,
    Seal,
}

impl At {
    const fn asks(self) -> (&'static [Step<'static>], Option<Goal>) {
        match self {
            Self::Number => (&WHO, None),
            Self::Access | Self::Started => (&[NOW], None),
            Self::Unseal => (&UNSEAL, Some(Goal::Unsealed)),
            Self::Battery => (&[Step::Read(CONTROL, 2)], None),
            Self::Has | Self::Hears => (&[], None),
            Self::Reset => (&RESET, Some(Goal::Started)),
            Self::OpenAll => (&OPEN_ALL, Some(Goal::Open)),
            Self::BeginUpdate => (&BEGIN_UPDATE, Some(Goal::Updating)),
            Self::EndUpdate => (&END_UPDATE, Some(Goal::Updated)),
            Self::Gauging => (&HOW, None),
            Self::Seal => (&SEAL, Some(Goal::Sealed)),
        }
    }
}

/// Makes sure that it knows the battery. It nearly always does, because it stays on with the device off.
pub async fn start(bus: &Bus) -> Result<(), Fault> {
    let (mut at, mut entries, mut is_taught) = (At::Number, BATTERY.iter(), false);
    loop {
        let entry = match at {
            At::Has | At::Hears => entries.next(),
            _ => {
                entries = BATTERY.iter();
                None
            }
        };
        let change = entry.map(|entry| entry.change());
        let value = change.as_ref().map(|(change, length, end)| match at {
            // Upstream waits a fourth of the first. The clock of the tasks is too coarse for it.
            At::Hears => [Step::Write(&change[..*length]), Step::Wait(1), Step::Write(end), Step::Wait(10)],
            _ => [Step::Write(&change[..3]), ANSWER, DATA_NOW, ANSWER],
        });
        let (steps, goal) = value.as_ref().map_or_else(|| at.asks(), |value| (&value[..], None));
        let word = go(bus, steps, goal).await?;
        let now = Operation(word);
        at = match at {
            At::Number if word != NUMBER => return Err(Fault::IsNot(word)),
            At::Number => At::Access,
            At::Access if now.access() == Some(Access::Sealed) => At::Unseal,
            At::Access | At::Unseal => At::Started,
            At::Started if now.has_started() && !now.is_updating() => At::Battery,
            At::Battery if is_first_battery(word) => At::Has,
            At::Has if entry.is_none() => At::Gauging,
            At::Has if entry.is_some_and(|entry| entry.is(word.to_le_bytes())) => At::Has,
            At::Has if is_taught => return Err(Fault::Forgot),
            At::Started | At::Battery | At::Has => {
                log::say!(Level::Info, "power", "the gauge learns the battery");
                is_taught = true;
                At::Reset
            }
            At::Reset if now.access() != Some(Access::Full) => At::OpenAll,
            At::Reset | At::OpenAll => At::BeginUpdate,
            At::BeginUpdate => At::Hears,
            At::Hears if entry.is_none() => At::EndUpdate,
            At::Hears => At::Hears,
            At::EndUpdate => At::Has,
            At::Gauging => {
                log::say!(Level::Debug, "power", "the gauge: {:?}", Gauging(word));
                At::Seal
            }
            At::Seal => return Ok(()),
        };
    }
}

/// Does these, waits until it got there, and gives what it said last. It may not answer while it changes, so an error only
/// counts at the end of the time.
async fn go(bus: &Bus, mut steps: &[Step<'_>], goal: Option<Goal>) -> Result<u16, Fault> {
    let mut end = None;
    loop {
        let mut word = [0; 2];
        let done = bus.run(ADDRESS, steps, &mut word).await;
        let word = u16::from_le_bytes(word);
        match (goal, end) {
            (None, _) => {
                done?;
                return Ok(word);
            }
            (Some(goal), None) => {
                done?;
                end = Some(Instant::now() + Duration::from_millis(goal.time()));
                steps = &[NOW];
            }
            (Some(goal), _) if done.is_ok() && goal.is_there(Operation(word)) => return Ok(word),
            (Some(goal), Some(end)) if Instant::now() >= end => {
                return Err(done.err().map_or(Fault::Late(goal), Fault::Bus));
            }
            _ => steps = &[Step::Wait(5), NOW],
        }
    }
}
