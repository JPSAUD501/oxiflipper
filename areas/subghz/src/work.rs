// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use core::num::NonZeroU32;

use oxiflipper_design::{Line, Text};
use oxiflipper_files::Decimal;
use oxiflipper_gps::{self as gps, Time};
use oxiflipper_ports::codes::{
    self as subghz, Code, Codes, Fact, Key, Name, Protocol, Radio, Remote, Secret, Selection, Step, Strength,
};
use oxiflipper_ports::{Antenna, Barred, Copies, Limits, Region, SerialPins};
use oxiflipper_protocol::oxi::{Effect, SubghzFrequency};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Stamp;
pub use oxiflipper_transmit::{How, Which};
use oxiflipper_ui::{Needs, Stays, Words};

use crate::{
    Brand, Chosen, Course, Gist, Given, Model, Modulation, Module, Numbers, Options, Repeats, Report, Reports, WhenFull,
};

/// The name of a folder in the one that the area has.
pub type Inside = Text<64>;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a path in")]
pub enum Work {
    /// Keeps what it hears in [`Held`](crate::Held), and gives each one as [`Found::Heard`].
    Listen(Listening),
    /// Does for the list what listening left for later while a screen of another part was over it.
    Settle {
        saves_all: bool,
    },
    /// Reads what was heard before back into [`Held`](crate::Held), and gives each one as [`Found::Heard`]. Until then
    /// nothing that is heard goes to the card, so that nothing takes the place of what is there.
    Recall,
    /// Forgets all that was heard, on the card too.
    StartOver,
    /// Forgets the one in this place.
    Remove(u8),
    /// What the last time left without a name, as [`Found::Waiting`].
    LookBack,
    /// Goes through the frequencies until the strongest one rests, which is [`Found::Frequency`].
    Find(Finding),
    /// Sends again what it hears. No other work sends without a key for each signal.
    Repeat(Repeating),
    /// Says once a second where the device is and whether the radio outside answers.
    Watch(Watching),
    /// Writes what it hears to the draft as it comes.
    Record(Recording),
    /// The same into a new file, for so many seconds.
    RecordTo {
        how: Recording,
        path: Line,
        seconds: u32,
    },
    /// Gives what comes as it comes, for somebody who prints it, and keeps nothing.
    Follow {
        from: Stream,
        gives: Gives,
    },
    /// Finds all that is in a file of recordings.
    Decode {
        what: What,
        /// Which of them it also gives as [`Found::Opened`], where 0 is the first.
        opens: Option<u8>,
    },
    /// Reads what there is to know about it, as [`Found::Opened`].
    Open {
        what: What,
    },
    Send(Sending),
    /// Waits for what the old remote says while a receiver learns the new one, and is over with it.
    Learn(Learning),
    /// The saved remotes of this maker, without the one that has this path. Each is a [`Found::File`], with the folder that
    /// it is in.
    Others {
        maker: Course,
        path: Line,
    },
    /// Finds what the maker of a new remote needs on the card, and gives it numbers as [`Found::Rolled`]. It fails with
    /// [`Unsupported`](oxiflipper_protocol::oxi::ProblemCode::Unsupported) when the card does not have it.
    Roll {
        model: Model,
        /// Those that a person typed, to be made whole. It fails when no remote has them.
        typed: Option<Numbers>,
    },
    /// Makes a name for something new, and looks which of those that the device proposes are taken, as [`Found::Names`].
    LookForNames {
        /// What it is.
        word: Words,
        /// When it came. None is now.
        when: Option<Stamp>,
    },
    /// Never writes over anything: see [`Found::NameTaken`].
    Save {
        what: What,
        name: Line,
    },
    /// Writes what it hears first, or what is in a recording, into a new file, exactly as it came. It is
    /// [`Found::Opened`] then.
    Keep {
        path: Line,
        from: Origin,
    },
    /// Writes a remote that a program described. Never over anything either.
    Make {
        path: Line,
        radio: Radio,
        code: Code,
    },
    /// Makes a new remote for a program, which is [`Found::Opened`] then. When something has that name, the free one is
    /// [`Found::NameTaken`], as a path, and it is only made there with `is_numbered`.
    Create {
        path: Line,
        model: Model,
        given: Given,
        is_numbered: bool,
    },
    /// Which kinds of this maker the card has what is needed for, as [`Found::Known`]. Without a maker there is nothing to
    /// look for.
    LookForKeys(Option<Brand>),
    /// Which of the two files with keys of makers have any, as [`Found::Makers`].
    LookForMakers,
    /// Makes an encrypted file from a plain one with keys or a table. The name is as in [`Work::Create`].
    Encrypt {
        path: Line,
        from: Line,
        /// None is one by chance.
        start: Option<[u8; 16]>,
        is_numbered: bool,
    },
    /// Changes a saved remote, which is [`Found::Opened`] then. It sends nothing.
    Change {
        path: Line,
        to: Changes,
    },
    List {
        folder: Inside,
    },
    /// Where the device may send.
    ReadRegion,
    /// The modulations of the person, each one as [`Found::Own`].
    ReadOwn,
    /// The frequencies of the person.
    ReadLists,
    /// Gives them as they are after it, too.
    ChangeLists(ListEdit),
}

/// How the radio is set.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Setting {
    pub frequency: u32,
    pub modulation: Chosen,
    pub antenna: Antenna,
    pub copies: Copies,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Listening {
    pub setting: Setting,
    /// Goes from one frequency to the next until something is louder than this.
    pub hop: Option<Strength>,
    pub selection: Selection,
    /// What it hears beside the remotes.
    pub reports: Reports,
    pub finds_unknown: bool,
    pub repeats: Repeats,
    pub when_full: WhenFull,
    pub saves_all: bool,
    pub gps: Option<Serial>,
    /// It is over with the first remote, which it also gives as [`Found::Opened`].
    pub ends_with_first: bool,
}

/// Where that comes from which a command prints.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a path in")]
pub enum Stream {
    Air(Setting),
    /// A recording, as if it came now.
    File(Line),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Gives {
    /// Each press of a remote, as [`Found::Opened`].
    Codes,
    /// As [`Found::Pulses`].
    Pulses,
    /// As [`Found::Louder`].
    Strength,
}

/// Where a signal comes from that is kept.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a path in")]
pub enum Origin {
    Air(Listening),
    /// The one with this number, where 0 is the first.
    Recording {
        path: Line,
        which: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Recording {
    pub setting: Setting,
    pub above: Option<Strength>,
    /// It goes on with the one that is there, of which there are so many tenths of a second. None for a new one.
    pub after: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Finding {
    /// What is quieter does not count.
    pub above: Strength,
    pub antenna: Antenna,
    /// None goes on until something is found.
    pub seconds: Option<u32>,
    /// It is over with the last of so many.
    pub presses: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Repeating {
    pub setting: Setting,
    pub hop: Option<Strength>,
    /// How often it sends each one, whole.
    pub each: u32,
    pub limits: Limits,
    /// None goes on until it is stopped.
    pub seconds: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Watching {
    pub gps: Option<Serial>,
    /// Whether to look for the radio outside.
    pub looks_outside: bool,
    /// It is over once it knows all that there is to know, and after so many seconds in any case.
    pub seconds: Option<u32>,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Learning {
    pub setting: Setting,
    /// The file of the new remote has registers of its own, so it is heard with those and not with a modulation.
    pub like_file: Option<Line>,
    pub wants: Wants,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Wants {
    /// What a remote of this kind says when it teaches, which is [`Found::Seed`].
    Seed(Protocol),
    /// The remote of this maker that has the seed. It is kept in [`Held`](crate::Held) with both, and is [`Found::Heard`].
    Remote { maker: Course, seed: NonZeroU32 },
}

/// Where the GPS speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Serial {
    pub pins: SerialPins,
    /// None looks for it.
    pub speed: Option<u32>,
}

/// A place on the ground, in millionths of a degree.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Where {
    pub latitude: i32,
    pub longitude: i32,
}

/// How it goes with the GPS.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Sky {
    /// Nothing that makes sense came yet.
    Looking,
    /// Nor did it at any speed.
    NoAnswer,
    Speaks {
        /// None while it sees too few satellites.
        place: Option<Where>,
        satellites: Option<u8>,
        time: Option<Time>,
        /// At which it is understood.
        speed: u32,
    },
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a path in")]
pub enum What {
    /// [`Held`](crate::Held) has it here.
    Heard(u8),
    File(Line),
    /// The recording that has no name yet.
    Draft,
    /// A remote that is made when it is saved, and is nowhere before.
    New {
        model: Model,
        numbers: Numbers,
    },
    /// What a program described. It goes out as it is, and nobody has it after that.
    Told {
        frequency: u32,
        modulation: Modulation,
        code: Code,
    },
    /// Only the carrier, on this frequency, until it is stopped.
    Wave(u32),
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Sending {
    pub what: What,
    pub which: Which,
    pub how: How,
    /// What the old remote of the person said. The remote has it from now on, in its file too, or its receiver would not
    /// know it for one of its own.
    pub seed: Option<NonZeroU32>,
    /// How far a rolling counter goes with it.
    pub moves: Step,
    pub limits: Limits,
    pub antenna: Antenna,
    pub copies: Copies,
}

impl Sending {
    pub(crate) const fn without_what(&self) -> oxiflipper_transmit::Sending {
        let Self { which, how, seed, moves, limits, antenna, copies, .. } = *self;
        oxiflipper_transmit::Sending { which, how, seed, moves, limits, antenna, copies }
    }
}

/// How a program says a button. Nothing is the one that was saved.
pub(crate) fn button(name: &str) -> Option<Which> {
    Some(Which::Key(match name {
        "" => Key::Ok,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        code => return u8::from_str_radix(code, 16).ok().map(Which::Button),
    }))
}

/// What a person changes about a counter.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Counter {
    Is(u32),
    /// By the number that this way to move has in the file.
    Moves(u32),
}

/// What changes in a saved remote. The rest stays as it is.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Changes {
    pub counter: Option<u32>,
    /// How the counter moves.
    pub mode: Option<u32>,
    pub button: Option<u8>,
    pub serial: Option<u32>,
    pub seed: Option<u32>,
    pub maker: Option<Name>,
    pub frequency: Option<u32>,
}

impl From<Counter> for Changes {
    fn from(counter: Counter) -> Self {
        match counter {
            Counter::Is(number) => Self { counter: Some(number), ..Self::default() },
            Counter::Moves(mode) => Self { mode: Some(mode), ..Self::default() },
        }
    }
}

impl Changes {
    /// Whether the code is another one with them.
    pub(crate) const fn are_in_code(&self) -> bool {
        let Self { counter, button, serial, seed, maker, .. } = self;
        counter.is_some() || button.is_some() || serial.is_some() || seed.is_some() || maker.is_some()
    }
}

/// What the card has of the secrets that some kinds of remote need.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Tables {
    pub has_makers: bool,
    pub has_nice: bool,
    pub has_alutech: bool,
}

/// The two lists of frequencies that a person has in `setting_user`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum List {
    Mine,
    Hopping,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum ListEdit {
    Add(List, u32),
    /// One of them, and not all that are the same.
    Remove(List, u32),
    /// Whether the ones that come with the firmware are there too.
    Ours(bool),
    /// Where listening begins, for the other firmware as well.
    First(u32),
}

impl Work {
    /// Where the signals of the radio go as well. Whoever begins it gives the radio what that takes.
    #[must_use]
    pub const fn copies(&self) -> Copies {
        match self {
            Self::Listen(Listening { setting, .. })
            | Self::Keep { from: Origin::Air(Listening { setting, .. }), .. }
            | Self::Record(Recording { setting, .. })
            | Self::RecordTo { how: Recording { setting, .. }, .. }
            | Self::Repeat(Repeating { setting, .. })
            | Self::Learn(Learning { setting, .. }) => setting.copies,
            Self::Send(Sending { copies, .. }) => *copies,
            _ => Copies { on_speaker: false, on_pin: false },
        }
    }

    /// Where a GPS speaks meanwhile.
    #[must_use]
    pub const fn gps(&self) -> Option<Serial> {
        match self {
            Self::Listen(Listening { gps, .. })
            | Self::Keep { from: Origin::Air(Listening { gps, .. }), .. }
            | Self::Watch(Watching { gps, .. }) => *gps,
            _ => None,
        }
    }
}

impl oxiflipper_ui::Work for Work {
    /// The key of a recording may go up and down while it is sent.
    fn becomes(&self, next: &Self) -> bool {
        match (self, next) {
            (Self::Send(now), Self::Send(next)) => {
                let now_as_next = oxiflipper_transmit::Sending { how: next.how, ..now.without_what() };
                now_as_next == next.without_what() && now.what == next.what
            }
            _ => false,
        }
    }

    fn effect(&self) -> Effect {
        match self {
            Self::Decode { .. }
            | Self::Open { .. }
            | Self::Recall
            | Self::LookBack
            | Self::Watch(_)
            | Self::Roll { .. }
            | Self::LookForNames { .. }
            | Self::LookForKeys(_)
            | Self::LookForMakers
            | Self::Follow { from: Stream::File(_), .. }
            | Self::List { .. }
            | Self::Others { .. }
            | Self::ReadRegion
            | Self::ReadOwn
            | Self::ReadLists => Effect::Reads,
            // The last three are what was left of the first, and write what that does. The person was asked when something
            // would be lost. It is done later, when no key says it any more, so none of them can wait for one.
            Self::Listen(_)
            | Self::Record(_)
            | Self::Find(_)
            | Self::Learn(_)
            | Self::Follow { from: Stream::Air(_), .. }
            | Self::Settle { .. }
            | Self::StartOver
            | Self::Remove(_) => Effect::Listens,
            Self::Save { .. }
            | Self::Make { .. }
            | Self::Create { .. }
            | Self::Encrypt { .. }
            | Self::RecordTo { .. }
            | Self::Keep { .. }
            | Self::ChangeLists(_) => Effect::Changes,
            Self::Change { .. } => Effect::Replaces,
            Self::Send(_) | Self::Repeat(_) => Effect::Sends,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Listen(how) => hearing(how),
            Self::Record(Recording { setting, .. }) | Self::RecordTo { how: Recording { setting, .. }, .. } => {
                heard(setting)
            }
            Self::Follow { from: Stream::Air(setting), .. } => heard(setting),
            Self::Send(Sending { antenna, copies, .. }) => both(radio(*antenna), copied(*copies)),
            Self::Learn(Learning { setting, .. }) | Self::Repeat(Repeating { setting, .. }) => heard(setting),
            Self::Find(Finding { antenna, .. }) => radio(*antenna),
            Self::Keep { from, .. } => match from {
                Origin::Air(how) => hearing(how),
                Origin::Recording { .. } => Needs::NOTHING,
            },
            Self::Watch(Watching { gps, looks_outside, .. }) => {
                both(if *looks_outside { Needs::SUBGHZ_OUTSIDE } else { Needs::NOTHING }, serial(*gps))
            }
            Self::Settle { .. }
            | Self::Recall
            | Self::StartOver
            | Self::Remove(_)
            | Self::LookBack
            | Self::Follow { from: Stream::File(_), .. }
            | Self::LookForMakers
            | Self::Decode { .. }
            | Self::Open { .. }
            | Self::Others { .. }
            | Self::Roll { .. }
            | Self::LookForNames { .. }
            | Self::Save { .. }
            | Self::Make { .. }
            | Self::Create { .. }
            | Self::LookForKeys(_)
            | Self::Encrypt { .. }
            | Self::Change { .. }
            | Self::List { .. }
            | Self::ReadRegion
            | Self::ReadOwn
            | Self::ReadLists
            | Self::ChangeLists(_) => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Listen(_) => "subghz.listen",
            Self::Settle { .. } | Self::Recall | Self::StartOver | Self::Remove(_) | Self::LookBack => "subghz.heard",
            Self::Find(_) => "subghz.find",
            Self::Repeat(_) => "subghz.repeat",
            Self::Watch(_) => "subghz.status",
            Self::Record(_) | Self::RecordTo { .. } => "subghz.record",
            Self::Decode { .. } => "subghz.decode",
            Self::Open { .. } => "subghz.facts",
            Self::Send(_) => "subghz.send",
            Self::Learn(_) => "subghz.teach",
            Self::Roll { .. } => "subghz.new",
            Self::LookForNames { .. } => "subghz.names",
            Self::Save { .. } | Self::Make { .. } => "subghz.save",
            Self::Keep { .. } => "subghz.keep",
            Self::Create { .. } => "subghz.create",
            Self::LookForKeys(_) => "subghz.kinds",
            Self::Follow { .. } => "subghz.follow",
            Self::LookForMakers => "subghz.makers",
            Self::Encrypt { .. } => "subghz.encrypt",
            Self::Change { .. } => "subghz.edit",
            Self::List { .. } | Self::Others { .. } => "subghz.list",
            Self::ReadRegion => "subghz.region",
            Self::ReadOwn => "subghz.modulations",
            Self::ReadLists | Self::ChangeLists(_) => "subghz.frequencies",
        }
    }
}

/// The one that looks outside first uses the one inside when nothing is there. Whatever is in the way of that one is in
/// the way of the other one too.
const fn radio(antenna: Antenna) -> Needs {
    match antenna {
        Antenna::Inside => Needs::SUBGHZ,
        Antenna::Outside | Antenna::Automatic => Needs::SUBGHZ_OUTSIDE,
    }
}

/// None of these share anything, or this would not compile.
const _: Needs = Needs::SUBGHZ_OUTSIDE
    .and(Needs::SPEAKER)
    .expect("they share nothing")
    .and(Needs::SUBGHZ_COPY_ON_17)
    .expect("they share nothing")
    .and(Needs::SERIAL)
    .expect("they share nothing")
    .and(Needs::SERIAL_C)
    .expect("they share nothing");

fn both(one: Needs, other: Needs) -> Needs {
    one.and(other).unwrap_or(one)
}

fn heard(setting: &Setting) -> Needs {
    both(radio(setting.antenna), copied(setting.copies))
}

fn copied(Copies { on_speaker, on_pin }: Copies) -> Needs {
    let speaker = if on_speaker { Needs::SPEAKER } else { Needs::NOTHING };
    both(speaker, if on_pin { Needs::SUBGHZ_COPY_ON_17 } else { Needs::NOTHING })
}

fn hearing(how: &Listening) -> Needs {
    both(heard(&how.setting), serial(how.gps))
}

const fn serial(gps: Option<Serial>) -> Needs {
    match gps {
        Some(Serial { pins: SerialPins::Pins13And14, .. }) => Needs::SERIAL,
        Some(Serial { pins: SerialPins::Pins15And16, .. }) => Needs::SERIAL_C,
        None => Needs::NOTHING,
    }
}

/// Why something of the list goes when the next signal comes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Goes {
    /// There is no more room, and the oldest one makes some.
    Oldest,
    /// There is only room for the bits of one that nobody knows.
    Unknown,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put a file in")]
pub enum Found {
    Heard(Heard),
    /// The place of an old one is for a new one now.
    Forgotten(u8),
    /// What the next signal may take away that nobody saved, said before it does.
    GoesNext(Option<Goes>),
    /// No card takes what is heard, so it is only here.
    NotKept,
    /// Whether the card does not have all of the list yet, as far as the one who listens can bring it there.
    IsDue(bool),
    /// Nobody sends, and it is time that the card gets the rest.
    Rests,
    /// Two rows were the same remote, which is one now and was heard so often.
    Joined {
        into: u8,
        gone: u8,
        times: u8,
    },
    /// Somebody found out who made the remote.
    Made {
        at: u8,
        name: Name,
    },
    /// A file of the person has this one already, with this name.
    Named {
        at: u8,
        name: Line,
    },
    /// There is no room for another one.
    Full,
    /// How many the last listening heard that nobody saved, and whether a recording has no name yet.
    Waiting {
        heard: u8,
        has_recording: bool,
    },
    /// How loud it was in one round over the frequencies, and what is strong enough to be it.
    Near {
        strength: Strength,
        now: Option<Strongest>,
    },
    /// It rests, so this is it.
    Frequency(Strongest),
    /// What the repeater heard goes out from now on, or that is over.
    Repeats(bool),
    Sky(Sky),
    /// Whether a radio outside answers.
    HasModule(bool),
    /// Which radio it is. Only said for the one outside.
    IsOutside,
    /// The radio outside is gone, and the one inside goes on.
    IsInside,
    /// How loud it is, and how much is recorded, in tenths of a second. Ten times each second, and of a listening only when
    /// that is another step of what a screen shows.
    Louder {
        strength: Strength,
        tenths: u32,
    },
    /// What came, in its order.
    Pulses(Burst),
    /// The card was too slow for some of it.
    Lost,
    Opened(Opened),
    /// The first numbers of a new remote.
    Rolled(Numbers),
    /// What the old remote said.
    Seed(NonZeroU32),
    /// The names that the device proposes.
    Names {
        /// Made for it, and free.
        made: Line,
        /// One bit for each of the others that something has.
        taken: u8,
    },
    /// Nothing was saved. This name is free.
    NameTaken(Line),
    File {
        name: Line,
        is_folder: bool,
    },
    /// So many whole signals went out.
    Sent(u32),
    /// It did not send, and this is why.
    Barred(Barred),
    NoModule,
    /// The radio did not get to its frequency.
    NoRadio,
    /// The chip cannot be set as the modulation says.
    BadModulation,
    /// The person does not have a modulation of that name any more.
    NoModulation,
    Fault(Fault),
    /// None when nobody told the device where it is.
    Region(Option<Region>),
    /// In so many minutes it may send again in each of these bands. Zero where it still may.
    Waits([u8; Region::BANDS]),
    Tables(Tables),
    /// Of the keys that come with the firmware, and of those of the person.
    Makers([bool; 2]),
    /// One bit for each kind of a maker, when the card has what it needs.
    Known(u8),
    Lists(Lists),
    /// Where listening begins, as the file of the lists has it.
    First(u32),
    Own(Name),
}

/// Some pulses in a row, as many as one piece of news has room for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Burst {
    pulses: [Pulse; Self::MOST],
    count: u8,
}

impl Burst {
    const MOST: usize = 32;

    pub(crate) fn of(pulses: &[Pulse]) -> Self {
        let mut burst = Self { pulses: [Pulse::low(0); Self::MOST], count: 0 };
        for (place, pulse) in burst.pulses.iter_mut().zip(pulses) {
            *place = *pulse;
            burst.count += 1;
        }
        burst
    }

    pub fn pulses(&self) -> &[Pulse] {
        &self.pulses[..usize::from(self.count)]
    }
}

/// A frequency, and how strong it was there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Strongest {
    pub hertz: u32,
    pub strength: Strength,
}

/// Where a file stops making sense.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Fault {
    /// Counted from 1. When something is missing, it is the last one.
    pub line: u32,
    /// Empty when nobody knows which one.
    pub field: Text<24>,
    pub wrong: Wrong,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Wrong {
    /// It is a file of something else.
    OtherFile,
    Newer,
    Missing,
    /// Such as a protocol that nobody here knows.
    Unknown,
    /// Too many of something, or not enough.
    Count,
    Value,
}

/// One signal, as a list needs it. The rest of it stays in [`Held`](crate::Held).
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Heard {
    pub at: u8,
    pub gist: Gist,
    /// Whose key opened it, when the kind alone says little, or how the text of a page begins. Of one that is saved it is
    /// the name.
    pub maker: Option<Name>,
    pub strength: Strength,
    pub times: u8,
    pub is_saved: bool,
    /// The one that is there was pressed again.
    pub is_again: bool,
}

/// All that a screen says about a signal.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Opened {
    /// Zero for the file of a page that does not say it.
    pub frequency: u32,
    /// None for one that was made for a file.
    pub modulation: Option<Modulation>,
    /// Where it was heard.
    pub place: Option<Where>,
    pub kind: Kind,
    /// When it came, or when its file was written.
    pub when: Stamp,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a code in")]
pub enum Kind {
    Code {
        code: Code,
        means: Meaning,
        /// How its counter moves, from its file.
        mode: u32,
    },
    /// Bits that no protocol knows.
    Bits {
        bits: u32,
        pulse: u32,
    },
    Recording {
        milliseconds: u32,
        pulses: u32,
    },
    Report(Report),
}

/// What the protocol of a code says about it, so that a screen has it without the protocols.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Meaning {
    pub remote: Option<Remote>,
    /// Which button Up, Down, Left and Right stand for.
    pub(crate) arrows: [Option<u8>; 4],
    pub(crate) facts: [Option<Fact>; Fact::MOST],
}

impl Kind {
    /// The same in both languages.
    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Code { code, .. } => code.protocol().name(),
            Self::Bits { .. } => "BinRAW",
            Self::Recording { .. } => "RAW",
            Self::Report(report) => report.kind(),
        }
    }
}

/// What a person has in `setting_user`, as a program gets it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Lists {
    mine: [SubghzFrequency; Lists::MOST],
    hopping: [SubghzFrequency; Lists::MOST],
    pub has_ours: bool,
}

impl Lists {
    /// Of each of the two. What is over it in the file stays there, and is used by listening all the same.
    pub const MOST: usize = 16;

    pub const NONE: Self = Self {
        mine: [SubghzFrequency { hertz: 0 }; Self::MOST],
        hopping: [SubghzFrequency { hertz: 0 }; Self::MOST],
        has_ours: true,
    };

    /// At the end, as long as there is room.
    pub(crate) fn add(&mut self, list: List, frequency: u32) {
        let all = if list == List::Mine { &mut self.mine } else { &mut self.hopping };
        if let Some(place) = all.iter_mut().find(|place| place.hertz == 0) {
            place.hertz = frequency;
        }
    }

    pub fn of(&self, list: List) -> impl ExactSizeIterator<Item = u32> + '_ {
        self.all(list).iter().map(|frequency| frequency.hertz)
    }

    /// A place without one is a zero.
    pub(crate) fn all(&self, list: List) -> &[SubghzFrequency] {
        let all = if list == List::Mine { &self.mine } else { &self.hopping };
        let count = all.iter().position(|frequency| frequency.hertz == 0).unwrap_or(all.len());
        &all[..count]
    }
}

impl Where {
    /// None for numbers that are on no map.
    fn new(Decimal(latitude): Decimal, Decimal(longitude): Decimal) -> Option<Self> {
        let is_there = latitude.unsigned_abs() <= 90_000_000 && longitude.unsigned_abs() <= 180_000_000;
        is_there.then_some(Self { latitude: latitude as i32, longitude: longitude as i32 })
    }

    pub(crate) fn of_file(position: subghz::Position) -> Option<Self> {
        Self::new(position.latitude, position.longitude)
    }

    pub(crate) fn of_gps(position: gps::Position) -> Option<Self> {
        Self::new(position.latitude, position.longitude)
    }

    pub(crate) fn in_file(self) -> subghz::Position {
        subghz::Position { latitude: Decimal(self.latitude.into()), longitude: Decimal(self.longitude.into()) }
    }

    pub(crate) fn way_to(self, there: Self) -> gps::Way {
        let position = |place: Self| gps::Position {
            latitude: Decimal(place.latitude.into()),
            longitude: Decimal(place.longitude.into()),
        };
        position(self).way_to(&position(there))
    }
}

impl Meaning {
    pub fn read(codes: &dyn Codes, code: &Code, secret: &Secret) -> Self {
        let mut facts = [None; Fact::MOST];
        let mut places = facts.iter_mut();
        codes.facts(code, secret, &mut |fact| {
            if let Some(place) = places.next() {
                *place = Some(fact);
            }
        });
        let arrows = [Key::Up, Key::Down, Key::Left, Key::Right].map(|key| codes.button(code, key, secret));
        Self { remote: codes.remote(code, secret), arrows, facts }
    }

    pub fn button(&self, key: Key) -> Option<u8> {
        let [up, down, left, right] = self.arrows;
        match key {
            Key::Ok => self.remote.map(|remote| remote.button),
            Key::Up => up,
            Key::Down => down,
            Key::Left => left,
            Key::Right => right,
        }
    }

    pub fn facts(&self) -> impl Iterator<Item = Fact> + '_ {
        self.facts.iter().flatten().copied()
    }
}

impl Sky {
    pub(crate) const fn place(&self) -> Option<Where> {
        match self {
            Self::Speaks { place, .. } => *place,
            Self::Looking | Self::NoAnswer => None,
        }
    }
}

impl Opened {
    pub(crate) fn new(radio: &Radio, kind: Kind, when: Stamp) -> Self {
        let place = radio.position.and_then(Where::of_file);
        Self { frequency: radio.frequency, modulation: Modulation::of(&radio.preset), place, kind, when }
    }
}

impl Setting {
    pub(crate) fn of(options: &Options) -> Self {
        Self {
            frequency: options.frequency.get(),
            modulation: options.modulation,
            antenna: options.module.antenna(),
            copies: options.copies(),
        }
    }

    /// The same without the speaker.
    pub(crate) const fn silent(self) -> Self {
        Self { copies: Copies { on_speaker: false, ..self.copies }, ..self }
    }
}

impl Listening {
    pub(crate) fn of(options: &Options) -> Self {
        Self {
            setting: Setting::of(options),
            hop: options.hop.strength(),
            selection: options.selection(),
            reports: Reports::of(options),
            finds_unknown: options.unknown,
            repeats: options.repeats,
            when_full: options.when_full,
            saves_all: options.save_all,
            gps: options.serial(),
            ends_with_first: false,
        }
    }
}

impl Finding {
    pub(crate) fn of(options: &Options) -> Self {
        let above = Strength(options.find_above.get() as i16 * 10);
        Self { above, antenna: options.module.antenna(), seconds: None, presses: 1 }
    }
}

impl Watching {
    pub(crate) fn of(options: &Options) -> Self {
        // On Automatic nothing is missing without one.
        Self { gps: options.serial(), looks_outside: options.module == Module::Outside, seconds: None }
    }
}

impl Module {
    pub const fn antenna(self) -> Antenna {
        match self {
            Self::Automatic => Antenna::Automatic,
            Self::Inside => Antenna::Inside,
            Self::Outside => Antenna::Outside,
        }
    }
}
