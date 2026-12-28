// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, as values. [`run`](crate::run) does it.

use oxiflipper_design::{Line, Text};
use oxiflipper_files::{Error, Place};
use oxiflipper_infrared::Message;
use oxiflipper_ports::Fault;
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_signal::Carrier;
use oxiflipper_ui::{Both, Choice, Language, Needs, NewNames, Stays, Wrong};

use crate::{
    Heard,
    button::Kind,
    keys::{Learned, State},
};

/// The longest name of a button that a program can look for, in bytes.
pub(crate) const NAME: usize = 32;
/// How many bytes of [`Found::Row`]s go in one answer.
pub(crate) const ROWS: usize = 400;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum Work {
    /// Finds the buttons of a remote, and gives each one as [`Found::Key`]. Of a library it only says [`Found::Library`].
    Open { path: Line },
    /// Finds the names of a library, and gives each one as [`Found::Group`]. A remote is read as one, too.
    Library { path: Line },
    /// What one signal of a remote is: [`Found::Looks`].
    Look { path: Line, place: Place },
    /// Gives each signal that it hears, also when the same one comes again.
    /// While the session is the same, what no protocol knows adds up in [`Held`](crate::Held).
    Learn {
        hear_as: HearAs,
        session: u8,
        /// It ends after so many different ones. Without a number it goes on until it is stopped.
        most: Option<u8>,
        /// What was learned so far, which goes on the card before it listens. So an empty battery loses nothing.
        learned: Option<Learned>,
        /// The remote that it is for, when it is saved already.
        path: Line,
        /// For the name of the remote that something else gets, which was learned before and still waits.
        language: Language,
    },
    /// What the libraries that come with the firmware call this code: [`Found::Name`]. Those for this kind of remote come
    /// first.
    Name { kind: Kind, message: Message },
    /// Counts what was learned and not saved: [`Found::Waits`].
    Waits,
    /// Whether there is a module on pin 2: [`Found::Module`].
    Module,
    /// What was learned and not saved: what it is for as [`Found::Kind`], perhaps with [`Found::For`] and [`Found::Has`],
    /// and then each button as [`Found::Kept`].
    Draft { session: u8 },
    /// Each signal of a remote or a library as a [`Found::Row`], from this one on, for as long as they go in one answer.
    /// With a name only those that have it.
    List { path: Line, name: Text<NAME>, from: u32 },
    /// The buttons of each library that comes with the firmware, from this library on, in the same way. The first is 1.
    Libraries { from: u32 },
    /// It says after each time how many there were.
    Send { what: What, how: How, from: Through },
    /// Sends each signal of a library with this name once, from this number on, and to the other one when there is one. The
    /// first one is 1.
    Try { path: Line, name: Line, number: u32, to: Option<u32>, from: Through },
    /// Makes a name for a new remote, which is [`Found::Made`], and gives each one that is saved as [`Found::Remote`].
    Names { word: Line, names: NewNames },
    /// Gives each of the libraries that come with the firmware as [`Found::Remote`].
    Packs,
    /// For a program that reads along: each code as it comes, also those of a button that is held, as [`Found::Again`].
    /// What no protocol knows comes whole, as [`Found::Lengths`]. Nothing of it is kept.
    Follow { hear_as: HearAs },
    /// Goes through the recordings of a file, and says what each of them is: [`Found::Recording`], and then the codes in
    /// it. With another path all signals go there, each as what it is. One that says nothing goes as it was.
    Decode { from: Line, to: Option<Line> },
    /// Saves what was learned: a new remote with this name, or in the remote at this path.
    Save { to: To, learned: Learned },
    /// A new remote with the signal of a library that worked, and the others of the same device.
    Collect { path: Line, name: Line, number: u32, to: Line },
    Edit {
        path: Line,
        edit: Edit,
        /// What a program read before, and 0 when it does not say. It gets the buttons that are there after it, as
        /// [`Work::List`] gives them, and of a new one [`Found::Added`].
        revision: Option<u32>,
    },
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum To {
    /// When it is taken, nothing is saved, and a free one comes as [`Found::Free`].
    New(Line),
    Path(Line),
}

/// What changes in the file of a remote. All else stays as it is, letter by letter.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the name in")]
pub enum Edit {
    /// A new button, also of a remote that is not there yet.
    Insert {
        name: Line,
        /// When another one has the name, this one gets a number.
        is_numbered: bool,
        signal: Given,
        /// After the last one when there are not as many.
        at: usize,
    },
    /// Another signal for a button.
    Replace {
        which: Which,
        signal: Given,
    },
    /// Recordings become what a protocol says, when one knows all of it. Without a button, it is for every one.
    Recognize {
        which: Option<Which>,
    },
    Rename {
        which: Which,
        name: Line,
    },
    Delete {
        which: Which,
    },
    Move {
        which: Which,
        to: usize,
    },
    /// Only of a signal that no protocol knows. Nobody hears which carrier it had, so the one it has is a guess.
    Carrier {
        which: Which,
        frequency: u32,
    },
}

impl Edit {
    /// The place of the button that it is about, when that is known.
    pub(crate) const fn at(&self) -> Option<usize> {
        match self {
            Self::Replace { which: Which::At(at), .. }
            | Self::Recognize { which: Some(Which::At(at)) }
            | Self::Rename { which: Which::At(at), .. }
            | Self::Delete { which: Which::At(at) }
            | Self::Move { which: Which::At(at), .. }
            | Self::Carrier { which: Which::At(at), .. } => Some(*at),
            _ => None,
        }
    }
}

/// A button of a remote.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Which {
    /// Its place in the file, from 0.
    At(usize),
    /// The first one with this name, or "#12" for the twelfth one.
    Named(Text<NAME>),
}

/// A signal, and where it is.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum What {
    Saved {
        path: Line,
        place: Place,
    },
    /// The first one with this name, or "#12" for the twelfth one, when none is called that. Without a name it is the
    /// only one there.
    Named {
        path: Line,
        name: Text<NAME>,
    },
    /// The one of a library that a [`Work::Try`] sent with this number.
    Numbered {
        path: Line,
        name: Line,
        number: u32,
    },
    /// [`Held`](crate::Held) has it.
    Learned(Heard),
    /// It is nowhere.
    Given(Given),
    /// The same, as somebody typed it in one line.
    Typed(Carrier, Lengths<500>),
}

/// A signal that a program gave.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the lengths in")]
pub enum Given {
    Message(Message),
    Raw(Carrier, Lengths),
    /// The lengths are in this text file.
    File(Carrier, Text<64>),
}

/// In microseconds. What comes after a longer silence is another signal.
const LENGTHS: core::ops::RangeInclusive<u32> = 1..=1_000_000;

/// The length that a word of a list says.
pub fn length_of(word: &str) -> Option<u32> {
    word.parse().ok().filter(|length| LENGTHS.contains(length))
}

/// The lengths of a recording that a program gave. Seven bits to a byte, the lowest first, so that most of them take two.
/// There is room for all that one request can say, and as text a length takes at least twice as many bytes.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Lengths<const ROOM: usize = 420> {
    bytes: [u8; ROOM],
    end: u16,
}

impl<const ROOM: usize> Lengths<ROOM> {
    pub const EMPTY: Self = Self { bytes: [0; ROOM], end: 0 };

    /// One more. It says whether there was room, and whether a signal can have it.
    pub fn add(&mut self, length: u32) -> bool {
        let before = self.end;
        let is_added = LENGTHS.contains(&length) && self.push(length).is_some();
        if !is_added {
            self.end = before;
        }
        is_added
    }

    /// Numbers with a space between.
    pub fn read(text: &str, field: &'static str) -> Result<Self, Wrong> {
        let mut all = Self::EMPTY;
        for word in text.split_ascii_whitespace() {
            all.push(length_of(word).ok_or(Wrong::value(field))?).ok_or(Wrong::too_long(field))?;
        }
        if all.end == 0 { Err(Wrong::value(field)) } else { Ok(all) }
    }

    fn push(&mut self, mut length: u32) -> Option<()> {
        loop {
            let place = self.bytes.get_mut(usize::from(self.end))?;
            self.end += 1;
            *place = (length & 0x7F) as u8;
            length >>= 7;
            if length == 0 {
                return Some(());
            }
            *place |= 0x80;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = u32> {
        self.bytes[..usize::from(self.end)]
            .split_inclusive(|byte| byte & 0x80 == 0)
            .map(|bytes| bytes.iter().rev().fold(0, |length, byte| length << 7 | u32::from(byte & 0x7F)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum How {
    /// For as long as it is wanted, as while a key is down, and at least once.
    Held,
    Times(u32),
    /// As if a key was down for so many milliseconds.
    For(u32),
}

/// Where the light goes out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Through {
    Inside,
    /// A module on pin 2, with or without 5 V on pin 1 while it sends.
    Pin2 {
        is_powered: bool,
        /// The person said that what has the pin makes room.
        takes_over: bool,
    },
    /// The module when there is one, with its 5 V, and if not the light inside.
    Automatic,
}

/// What becomes of a signal that is heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum HearAs {
    /// By its protocol, or as it was heard when none knows it.
    Automatic,
    Known,
    Raw,
}

impl Choice for HearAs {
    const ALL: &'static [Self] = &[Self::Automatic, Self::Known, Self::Raw];

    fn key(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Known => "known",
            Self::Raw => "raw",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Automatic => Both("Automatic", "Automático"),
            Self::Known => Both("Known only", "Conhecidos"),
            Self::Raw => Both("As heard", "Como veio"),
        }
    }
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Open { .. }
            | Self::Library { .. }
            | Self::Look { .. }
            | Self::List { .. }
            | Self::Libraries { .. }
            | Self::Names { .. }
            | Self::Packs
            | Self::Decode { to: None, .. }
            | Self::Waits
            | Self::Module
            | Self::Name { .. }
            | Self::Draft { .. } => Effect::Reads,
            Self::Learn { .. } | Self::Follow { .. } => Effect::Listens,
            Self::Save { .. } | Self::Collect { .. } | Self::Edit { edit: Edit::Insert { .. }, .. } => Effect::Changes,
            Self::Edit { .. } | Self::Decode { to: Some(_), .. } => Effect::Replaces,
            Self::Send { .. } | Self::Try { .. } => Effect::Sends,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Open { .. }
            | Self::Library { .. }
            | Self::Look { .. }
            | Self::List { .. }
            | Self::Libraries { .. }
            | Self::Names { .. }
            | Self::Waits
            // Whoever has pin 2 gives it, or not.
            | Self::Module
            | Self::Packs
            | Self::Decode { .. }
            | Self::Name { .. }
            | Self::Draft { .. }
            | Self::Save { .. }
            | Self::Collect { .. }
            | Self::Edit { .. } => Needs::NOTHING,
            Self::Learn { .. } | Self::Follow { .. } | Self::Send { .. } | Self::Try { .. } => Needs::INFRARED,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Open { .. } | Self::Library { .. } => "infrared.open",
            Self::Look { .. } => "infrared.look",
            Self::List { .. } => "infrared.facts",
            Self::Libraries { .. } => "infrared.libraries",
            Self::Names { .. } => "infrared.remotes",
            Self::Packs => "infrared.packs",
            Self::Follow { .. } => "infrared.follow",
            Self::Decode { .. } => "infrared.decode",
            Self::Waits => "infrared.waits",
            Self::Module => "infrared.module",
            Self::Name { .. } => "infrared.name",
            Self::Draft { .. } => "infrared.learned",
            Self::Learn { .. } => "infrared.learn",
            Self::Save { .. } | Self::Collect { .. } | Self::Edit { edit: Edit::Insert { .. }, .. } => "infrared.save",
            Self::Edit { .. } => "infrared.edit",
            Self::Send { .. } => "infrared.send",
            Self::Try { .. } => "infrared.try",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the name in")]
pub enum Found {
    Key {
        name: Line,
        place: Place,
        state: State,
    },
    /// The file is a library, and not a remote.
    Library,
    /// It has so many signals with this name.
    Group {
        name: Line,
        count: u32,
    },
    Looks(Looks),
    /// One signal, as a program reads it: see [`row`].
    Row(Line),
    /// There was no room for the rows from this one on.
    More(u32),
    /// Of the remote that the rows are of.
    Revision(u32),
    /// The name that a new button got, and its place from 1.
    Added {
        name: Line,
        position: u32,
    },
    /// The name for a new remote, which no other one has.
    Made(Line),
    /// The name of a remote that is saved, without its folder and its type.
    Remote(Line),
    /// The name that was wanted has another remote. This one is free.
    Free(Line),
    Heard(Heard),
    /// The code before it again, because the button is still down.
    Again(Message),
    /// Of a signal that no protocol knows, one piece after the other.
    Lengths(Piece),
    /// The file is one with signals.
    Opened,
    /// There is a new file on the card for what is to be written, or nothing is.
    Ready,
    /// A signal of a file that is only lengths.
    Recording {
        name: Line,
        lengths: u16,
    },
    /// The next one says already what it is.
    Known,
    /// The signal of the file with this number, from 1, is none, and the work ends here.
    Broken {
        name: Line,
        number: u32,
    },
    /// This one could not be written, and that is why the work is about to fail.
    Unsaved {
        name: Line,
        number: u32,
    },
    /// What a library calls it.
    Name(Line),
    /// The device that the signals from here on are of, as a library says it. Empty when it does not.
    Model(Line),
    /// So many buttons were learned and not saved.
    Waits(usize),
    /// Whether there is a module on pin 2. Without one, what looked for it sends from the inside.
    Module(bool),
    /// What has pin 2, in its own words, when that is why the work is about to fail.
    HeldBy(Line),
    Kind(Kind),
    /// The remote that it is for.
    For(Line),
    /// The name of a button that this one has already.
    Has(Line),
    /// A button that was learned before, with the name that it had.
    Kept {
        name: Line,
        heard: Heard,
    },
    /// It had more lengths than any signal may have, as when somebody holds the button.
    TooLong,
    /// There is no room for another one that no protocol knows.
    Full,
    /// It came faster than it could be read.
    Missed,
    /// No protocol knows it, and only those were wanted.
    Unknown,
    /// Why the work is about to fail.
    Trouble(Trouble),
}

/// Some of the lengths of a signal.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Piece {
    /// How many the whole signal has.
    pub all: u16,
    /// Where these start in it.
    pub at: u16,
    lengths: [u32; Self::MOST],
}

impl Piece {
    const MOST: usize = 16;

    pub(crate) fn all(signal: &[u32]) -> impl Iterator<Item = Self> {
        signal.chunks(Self::MOST).enumerate().map(|(number, some)| {
            let mut lengths = [0; Self::MOST];
            lengths[..some.len()].copy_from_slice(some);
            Self { all: signal.len() as u16, at: (number * Self::MOST) as u16, lengths }
        })
    }

    pub fn lengths(&self) -> &[u32] {
        &self.lengths[..usize::from(self.all - self.at).min(Self::MOST)]
    }
}

/// What a signal is, to be read by a person.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Looks {
    Known(Message),
    Raw { frequency: u32, lengths: u16 },
    Broken(Trouble),
}

/// What a program reads of a signal, with the carrier and the number of lengths of a recording. It is in the order that `InfraredSignals` of the protocol says.
pub(crate) fn row(position: usize, known: Option<Message>, raw: Option<(u32, usize)>, name: &str) -> Line {
    use core::fmt::Write as _;
    let mut row = Text::<80>::from_format(format_args!("{position} "));
    // It has room for all of them.
    let _ = match known {
        Some(message) => {
            let (protocol, address, command) = (message.protocol().name(), message.address(), message.command());
            write!(row, "{protocol} {address:#04X} {command:#04X} ")
        }
        None => write!(row, "- - - "),
    };
    let _ = match raw {
        Some((frequency, lengths)) => write!(row, "{frequency} {lengths}"),
        None => write!(row, "- -"),
    };
    Line::from_format(format_args!("{} {name}", row.as_str()))
}

/// Why something did not work.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Trouble {
    pub reason: Reason,
    /// The line of the file, when it is to blame.
    pub line: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Reason {
    NotInfrared,
    Newer,
    Damaged,
    /// Its protocol has no room for such an address or command.
    NotSendable,
    TooLong,
    Gone,
    /// Another button has the name.
    Taken,
    /// The signal came apart on its way out.
    Late,
    /// The file is not the one that a program read.
    Changed,
    /// Something else has pin 2.
    PinInUse,
    /// The 5 V of the module did not start.
    NoPower(Fault),
    /// The receiver did not start, or stopped.
    NoEar,
    /// Nobody said why.
    Unsaid,
}

impl Reason {
    pub const fn code(self) -> ProblemCode {
        match self {
            Self::Late | Self::NoPower(_) | Self::NoEar | Self::Unsaid => ProblemCode::Failed,
            Self::NotInfrared | Self::Newer => ProblemCode::Unsupported,
            Self::Damaged | Self::NotSendable | Self::TooLong => ProblemCode::Damaged,
            Self::Gone => ProblemCode::NotFound,
            Self::Taken => ProblemCode::Exists,
            Self::Changed => ProblemCode::Changed,
            Self::PinInUse => ProblemCode::Busy,
        }
    }

    /// For a work that ended and did not say why. What is about the card has a screen that all areas share.
    pub const fn of(code: ProblemCode) -> Self {
        match code {
            ProblemCode::Unsupported => Self::NotInfrared,
            ProblemCode::Damaged => Self::Damaged,
            ProblemCode::NotFound => Self::Gone,
            ProblemCode::Exists => Self::Taken,
            ProblemCode::Changed => Self::Changed,
            _ => Self::Unsaid,
        }
    }
}

impl From<Reason> for Trouble {
    fn from(reason: Reason) -> Self {
        Self { reason, line: None }
    }
}

/// What is wrong with a signal.
impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        use oxiflipper_files::Fault;
        let reason = match error.fault {
            Fault::OtherKind => Reason::NotInfrared,
            Fault::OtherVersion(_) => Reason::Newer,
            Fault::OutOfRange => Reason::NotSendable,
            Fault::TooMany => Reason::TooLong,
            _ => Reason::Damaged,
        };
        Self { reason, line: Some(error.line) }
    }
}
