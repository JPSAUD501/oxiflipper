// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_ui::Stays;
use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{Antenna, Barred, Limits, Region};
use oxiflipper_protocol::oxi::{Effect, SubghzFrequency};
use oxiflipper_storage::Stamp;
use oxiflipper_subghz::{Code, Key, Name, Protocol, Radio, Secret, Selection, Step, Strength};
use oxiflipper_ui::Needs;

use crate::{Modulation, Module, Options, Repeats, WhenFull};

/// The name of a folder in the one that the area has.
pub type Inside = Text<64>;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a path in")]
pub enum Work {
    /// Keeps what it hears in [`Held`](crate::Held), and gives each one as [`Found::Heard`].
    Listen(Listening),
    /// Writes what it hears to the draft as it comes.
    Record(Recording),
    /// The same into a new file, for so many seconds.
    RecordTo {
        how: Recording,
        path: Line,
        seconds: u32,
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
    /// Which of the names that the device proposes are taken, as [`Found::Taken`].
    LookForNames,
    /// Never writes over anything: see [`Found::NameTaken`].
    Save {
        what: What,
        name: Line,
    },
    /// Writes a remote that a program described. Never over anything either.
    Make {
        path: Line,
        radio: Radio,
        code: Code,
    },
    /// Changes the counter of a saved remote. It sends nothing.
    Change {
        path: Line,
        to: Counter,
    },
    List {
        folder: Inside,
    },
    /// Where the device may send.
    ReadRegion,
    /// The frequencies of the person.
    ReadLists,
    /// Gives them as they are after it, too.
    ChangeLists(ListEdit),
}

/// How the radio is set.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Setting {
    pub frequency: u32,
    pub modulation: Modulation,
    pub antenna: Antenna,
    pub has_sound: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Listening {
    pub setting: Setting,
    /// Goes from one frequency to the next until something is louder than this.
    pub hop: Option<Strength>,
    pub selection: Selection,
    pub finds_unknown: bool,
    pub repeats: Repeats,
    pub when_full: WhenFull,
    pub saves_all: bool,
    /// It is over with the first remote, which it also gives as [`Found::Opened`].
    pub ends_with_first: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Recording {
    pub setting: Setting,
    pub above: Option<Strength>,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a path in")]
pub enum What {
    /// [`Held`](crate::Held) has it here.
    Heard(u8),
    File(Line),
    /// The recording that has no name yet.
    Draft,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Sending {
    pub what: What,
    pub which: Which,
    pub how: How,
    /// How far a rolling counter goes with it.
    pub moves: Step,
    pub limits: Limits,
    pub antenna: Antenna,
}

/// Which button of the remote.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Which {
    /// The one that this key of the device stands for.
    Key(Key),
    /// The one with this code.
    Button(u8),
}

impl Which {
    /// How a program says it. Nothing is the button that was saved.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(Self::Key(match name {
            "" => Key::Ok,
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            code => return u8::from_str_radix(code, 16).ok().map(Self::Button),
        }))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum How {
    /// For as long as the key is down, and at least one whole signal.
    Held,
    Times(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Counter {
    Is(u32),
    Moves(u32),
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
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Decode { .. }
            | Self::Open { .. }
            | Self::LookForNames
            | Self::List { .. }
            | Self::ReadRegion
            | Self::ReadLists => Effect::Reads,
            Self::Listen(_) | Self::Record(_) => Effect::Listens,
            Self::Save { .. } | Self::Make { .. } | Self::RecordTo { .. } | Self::ChangeLists(_) => Effect::Changes,
            Self::Change { .. } => Effect::Replaces,
            Self::Send(_) => Effect::Sends,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Listen(Listening { setting, .. })
            | Self::Record(Recording { setting, .. })
            | Self::RecordTo { how: Recording { setting, .. }, .. } => {
                let radio = radio(setting.antenna);
                if setting.has_sound { radio.and(Needs::SPEAKER).unwrap_or(radio) } else { radio }
            }
            Self::Send(Sending { antenna, .. }) => radio(*antenna),
            Self::Decode { .. } | Self::Open { .. } | Self::LookForNames | Self::Save { .. } | Self::Make { .. } => {
                Needs::NOTHING
            }
            Self::Change { .. } | Self::List { .. } | Self::ReadRegion | Self::ReadLists | Self::ChangeLists(_) => {
                Needs::NOTHING
            }
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Listen(_) => "subghz.listen",
            Self::Record(_) | Self::RecordTo { .. } => "subghz.record",
            Self::Decode { .. } => "subghz.decode",
            Self::Open { .. } => "subghz.facts",
            Self::Send(_) => "subghz.send",
            Self::LookForNames => "subghz.names",
            Self::Save { .. } | Self::Make { .. } => "subghz.save",
            Self::Change { .. } => "subghz.edit",
            Self::List { .. } => "subghz.list",
            Self::ReadRegion => "subghz.region",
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

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put a file in")]
pub enum Found {
    Heard(Heard),
    /// The place of an old one is for a new one now.
    Forgotten(u8),
    /// There is no room for another one.
    Full,
    /// Which radio it is. Only said for the one outside.
    IsOutside,
    /// How loud it is, ten times each second, and how much is recorded, in tenths of a second.
    Louder {
        strength: Strength,
        tenths: u32,
    },
    /// The card was too slow for some of it.
    Lost,
    Opened(Opened),
    /// One bit for each of the names that the device proposes.
    Taken(u8),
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
    Fault(Fault),
    /// None when nobody told the device where it is.
    Region(Option<Region>),
    Lists(Lists),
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
    Value,
}

/// One signal, as a list needs it. The rest of it stays in [`Held`](crate::Held).
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Heard {
    pub at: u8,
    /// None for bits that no protocol knows.
    pub protocol: Option<Protocol>,
    /// What tells it from the others of its kind: the last four digits of its serial or of its code.
    pub tail: u16,
    /// Whose key opened it, when the kind alone says little.
    pub maker: Option<Name>,
    pub strength: Strength,
    /// The one that is there was pressed again.
    pub is_again: bool,
}

/// All that a screen says about a signal.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Opened {
    pub radio: Radio,
    pub kind: Kind,
    /// When it came, or when its file was written.
    pub when: Stamp,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a code in")]
pub enum Kind {
    Code {
        code: Code,
        secret: Secret,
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

impl Setting {
    pub(crate) fn of(options: &Options) -> Self {
        Self {
            frequency: options.frequency.get(),
            modulation: options.modulation,
            antenna: options.module.antenna(),
            has_sound: options.sound,
        }
    }
}

impl Listening {
    pub(crate) fn of(options: &Options) -> Self {
        Self {
            setting: Setting::of(options),
            hop: options.hop.strength(),
            selection: options.selection(),
            finds_unknown: options.unknown,
            repeats: options.repeats,
            when_full: options.when_full,
            saves_all: options.save_all,
            ends_with_first: false,
        }
    }
}

impl Recording {
    pub(crate) fn of(options: &Options) -> Self {
        Self { setting: Setting::of(options), above: options.above.strength() }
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
