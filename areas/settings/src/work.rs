// SPDX-License-Identifier: GPL-3.0-only

//! What the pages want done, and who does it with the ports.

use oxiflipper_ports::{
    Clock, Files, Path, Stop,
    machine::{Ask, CardIs, Erase, Facts, Machine, Power, Speeds, Start, Told as Answer, Trouble, Whole},
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_ui::{Ending, Needs, Stays, Told, card_code};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Work {
    /// Says what this is now, and another one with it, again and again, for as long as the page is on.
    Watch(Topic, Option<Topic>),
    /// The same, once.
    Read(Topic),
    /// The seconds are at 0 when it does this, and the day stays.
    SetTime {
        hour: u8,
        minute: u8,
    },
    /// The time goes on.
    SetDate {
        year: u16,
        month: u8,
        day: u8,
    },
    Release,
    TakeBack,
    Measure,
    /// This card, and no other one.
    Format {
        serial: Option<u32>,
    },
    Restart(Start),
    Reset,
    Wipe,
}

/// What a page shows and does not know by itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Topic {
    Now,
    Power,
    Card,
    Facts,
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Watch(..) | Self::Read(_) => Effect::Reads,
            Self::SetTime { .. }
            | Self::SetDate { .. }
            | Self::Release
            | Self::TakeBack
            | Self::Measure
            | Self::Restart(_) => Effect::Changes,
            Self::Format { .. } | Self::Reset | Self::Wipe => Effect::Replaces,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Watch(..)
            | Self::Read(_)
            | Self::SetTime { .. }
            | Self::SetDate { .. }
            | Self::Release
            | Self::TakeBack
            | Self::Measure
            | Self::Format { .. }
            | Self::Restart(_)
            | Self::Reset
            | Self::Wipe => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Watch(..) => "settings.watch",
            Self::Read(Topic::Now) => "clock.read",
            Self::Read(Topic::Power) => "battery.read",
            Self::Read(Topic::Card) => "card.read",
            Self::Read(Topic::Facts) => "device.read",
            Self::SetTime { .. } | Self::SetDate { .. } => "clock.set",
            Self::Release => "card.release",
            Self::TakeBack => "card.use",
            Self::Measure => "card.measure",
            Self::Format { .. } => "card.format",
            Self::Restart(_) => "device.restart",
            Self::Reset => "device.reset",
            Self::Wipe => "device.wipe",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the facts in")]
pub enum Found {
    Now(Stamp),
    /// None while the gauge does not answer.
    Power(Option<Power>),
    Card(CardIs),
    Facts(Facts),
    Speeds(Speeds),
    /// What only a program asks about the card.
    Also(Also),
    /// Why it is about to end without what it was for.
    Trouble(Trouble),
}

/// What is on the card, and not what the card is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Also {
    pub trash_things: u32,
    pub trash_bytes: u64,
    /// A file of somebody else has the name of the one that keeps what is saved safe.
    pub is_blocked: bool,
}

impl Found {
    fn of(answer: Answer) -> Option<Self> {
        Some(match answer {
            Answer::Done => return None,
            Answer::Facts(facts) => Self::Facts(facts),
            Answer::Power(power) => Self::Power(power),
            Answer::Card(card) => Self::Card(card),
            Answer::Speeds(speeds) => Self::Speeds(speeds),
        })
    }
}

/// How often what is on a page is looked at again, in milliseconds.
const OFTEN: u64 = 2_000;
/// With a clock on it.
const EACH_SECOND: u64 = 1_000;

/// Starts the device again. This alone needs nothing from a card, so the page that is there without one can do it.
pub async fn restart(start: Start, machine: &dyn Machine, stop: &Stop, tell: &mut dyn FnMut(Told<Found>)) -> Ending {
    ended(ask(Ask::Restart(start), &Whole::new(machine), stop, tell).await, tell)
}

/// The works that only look: see [`run`].
pub async fn look(
    work: &Work,
    clock: &dyn Clock,
    machine: &dyn Machine,
    stop: &Stop,
    tell: &mut dyn FnMut(Told<Found>),
) -> Ending {
    let whole = Whole::new(machine);
    let ending = match *work {
        Work::Watch(first, second) => watch([Some(first), second], clock, &whole, stop, tell).await,
        Work::Read(topic) => read(topic, clock, &whole, stop, tell).await,
        _ => return Ending::Failed(ProblemCode::Unsupported),
    };
    ended(ending, tell)
}

/// Does one work. Whoever has the drivers calls this for each [`Order`](oxiflipper_ui::Order) of this area, passes what
/// it tells to the shell, and then how it ended.
pub async fn run(
    work: &Work,
    permit: Option<&oxiflipper_ui::Permit>,
    (clock, machine, files): (&dyn Clock, &dyn Machine, &mut Files<'_>),
    stop: &Stop,
    tell: &mut dyn FnMut(Told<Found>),
) -> Ending {
    let whole = Whole::new(machine);
    let ending = match *work {
        Work::Read(Topic::Card) => {
            let mut is_in_use = false;
            let mut tell_card = |told| {
                is_in_use |= matches!(&told, Told::Found(Found::Card(CardIs::InUse(_))));
                tell(told);
            };
            let ending = read(Topic::Card, clock, &whole, stop, &mut tell_card).await;
            if is_in_use {
                match look_at_files(files).await {
                    Ok(also) => tell(Told::Found(Found::Also(also))),
                    Err(error) => return Ending::Failed(card_code(error)),
                }
            }
            ending
        }
        Work::Watch(..) | Work::Read(_) => return look(work, clock, machine, stop, tell).await,
        Work::SetTime { hour, minute } => {
            ask(Ask::SetDate(Stamp { hour, minute, second: 0, ..clock.date() }), &whole, stop, tell).await
        }
        Work::SetDate { year, month, day } => {
            ask(Ask::SetDate(Stamp { year, month, day, ..clock.date() }), &whole, stop, tell).await
        }
        Work::Release => ask(Ask::Release, &whole, stop, tell).await,
        Work::TakeBack => ask(Ask::TakeBack, &whole, stop, tell).await,
        Work::Measure => ask(Ask::Measure, &whole, stop, tell).await,
        Work::Restart(start) => return restart(start, machine, stop, tell).await,
        Work::Format { serial } => {
            // How much was free until now is told first.
            let mut progress = |_, _| {};
            if let Ok(Answer::Card(card)) = whole.ask(Ask::Card, &mut progress).await {
                tell(Told::Found(Found::Card(card)));
            }
            erase(Erase::Card { serial }, permit, &whole, tell).await
        }
        Work::Reset => erase(Erase::Settings, permit, &whole, tell).await,
        Work::Wipe => erase(Erase::Everything, permit, &whole, tell).await,
    };
    ended(ending, tell)
}

fn ended(ending: Result<Ending, Trouble>, tell: &mut dyn FnMut(Told<Found>)) -> Ending {
    match ending {
        Ok(ending) => ending,
        Err(trouble) => {
            tell(Told::Found(Found::Trouble(trouble)));
            Ending::Failed(problem(trouble))
        }
    }
}

/// Only a file that is not ours is seen under this name.
const IN_THE_WAY: &str = "/ext/OXIFLIP.LOG";

async fn look_at_files(files: &mut Files<'_>) -> Result<Also, Error> {
    let totals = oxiflipper_trash::totals(files).await?;
    let is_blocked = match files.stat(Path::named(IN_THE_WAY)?).await {
        Ok(_) => true,
        Err(Error::NotFound) => false,
        Err(error) => return Err(error),
    };
    Ok(Also { trash_things: totals.things, trash_bytes: totals.bytes, is_blocked })
}

const fn problem(trouble: Trouble) -> ProblemCode {
    match trouble {
        Trouble::NoCard => ProblemCode::NoCard,
        Trouble::OtherCard => ProblemCode::Invalid,
        Trouble::InUse => ProblemCode::Busy,
        Trouble::Full => ProblemCode::Full,
        // Nothing can be written there, and that is not the lock of the device.
        Trouble::Locked | Trouble::Failed => ProblemCode::Failed,
    }
}

async fn ask(what: Ask, whole: &Whole<'_>, stop: &Stop, tell: &mut dyn FnMut(Told<Found>)) -> Result<Ending, Trouble> {
    let mut progress = |done, total| tell(Told::Progress { done, total });
    let Ok(answer) = stop.race(|| whole.ask(what, &mut progress)).await else { return Ok(Ending::Stopped) };
    if let Some(found) = Found::of(answer?) {
        tell(Told::Found(found));
    }
    Ok(Ending::Done)
}

/// It is not stopped: half of a card is no card.
async fn erase(
    what: Erase,
    permit: Option<&oxiflipper_ui::Permit>,
    whole: &Whole<'_>,
    tell: &mut dyn FnMut(Told<Found>),
) -> Result<Ending, Trouble> {
    let Some(permit) = permit else { return Ok(Ending::Failed(ProblemCode::Refused)) };
    let mut progress = |done, total| tell(Told::Progress { done, total });
    if let Some(found) = Found::of(whole.erase(permit, what, &mut progress).await?) {
        tell(Told::Found(found));
    }
    Ok(Ending::Done)
}

/// For a program, which wants an answer or the reason why there is none.
async fn read(
    topic: Topic,
    clock: &dyn Clock,
    whole: &Whole<'_>,
    stop: &Stop,
    tell: &mut dyn FnMut(Told<Found>),
) -> Result<Ending, Trouble> {
    let what = match topic {
        Topic::Now => {
            tell(Told::Found(Found::Now(clock.date())));
            return Ok(Ending::Done);
        }
        Topic::Power => Ask::Power,
        Topic::Card => Ask::Card,
        Topic::Facts => Ask::Facts,
    };
    let mut progress = |_, _| {};
    let Ok(answer) = stop.race(|| whole.ask(what, &mut progress)).await else { return Ok(Ending::Stopped) };
    let answer = answer?;
    let trouble = match &answer {
        Answer::Power(None) => Some(Trouble::Failed),
        Answer::Card(CardIs::None) => Some(Trouble::NoCard),
        _ => None,
    };
    if let Some(found) = Found::of(answer) {
        tell(Told::Found(found));
    }
    trouble.map_or(Ok(Ending::Done), Err)
}

async fn watch(
    topics: [Option<Topic>; 2],
    clock: &dyn Clock,
    whole: &Whole<'_>,
    stop: &Stop,
    tell: &mut dyn FnMut(Told<Found>),
) -> Result<Ending, Trouble> {
    let pause = if topics.contains(&Some(Topic::Now)) { EACH_SECOND } else { OFTEN };
    let mut is_first = true;
    loop {
        for topic in topics.into_iter().flatten() {
            // What the device is does not change.
            if topic == Topic::Facts && !is_first {
                continue;
            }
            // One that does not answer now may do so the next time, and the others go on.
            let _ = read(topic, clock, whole, stop, tell).await;
        }
        is_first = false;
        if stop.race(|| clock.sleep(pause)).await.is_err() {
            break;
        }
    }
    Ok(Ending::Stopped)
}
