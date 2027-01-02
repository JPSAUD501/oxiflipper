// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what is found.

use core::fmt::Write as _;

use oxiflipper_design::{Key, Line, Text};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_script::{Fault, Kind};
use oxiflipper_ui::{Needs, Stays};

/// A word or two that a script gives: a title, the name of a row, an answer.
pub type Short = Text<64>;

/// The path of a script that is kept, or of a folder inside of the ones that have scripts.
pub type Way = Text<96>;

/// How much of a text comes at a time.
pub type Piece = Text<200>;

/// How many bytes of a text are at hand at once.
pub const ROOM: usize = 1024;

/// The end of a text, for [`Run::look`] and [`Work::Printed`].
pub const END: u32 = u32::MAX;

/// How many rows of a list that a script made are at hand at once.
pub const ROWS: usize = 16;

/// The most bytes that a script can ask a person for.
pub const BYTES: usize = 32;

/// How many bytes of a drawing come at a time.
pub const DOTS: usize = 128;

#[derive(Clone, PartialEq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the paths in")]
pub enum Work {
    /// The scripts of a folder, inside of the two that have scripts, with the one that is paused or that ran last first.
    List { folder: Way, last: Way },
    /// Opens a script, says what it can do and gives a part of its text, from about this byte on.
    Read { path: Line, from: u32 },
    /// The line of a script with this number, and the text around it.
    Find { path: Line, line: u32 },
    /// A part of what the last one printed.
    Printed { from: u32 },
    /// Ends the one that is paused.
    End,
    /// Runs a script from its start, or goes on with the one that is paused.
    Run(Run),
    /// Runs one line, with the names of the lines before. The person said yes to what it and they do.
    Try { line: Line, count: u32, uses: Uses },
    /// Makes another file beside a script, with the same in it.
    Copy { path: Line },
    /// The paths of a folder for a program, after so many that it has.
    Paths { folder: Way, from: u32 },
    /// What a script does, and whether it can be read as code.
    Check { path: Line },
}

/// It is one work for as long as the script runs. What the person does in the meantime travels in it, and does not make it
/// another one.
#[derive(Clone, PartialEq, Debug, Stays)]
pub struct Run {
    pub path: Line,
    /// Another number each time that it is told to run or to go on.
    pub turn: u32,
    /// From its start, and not from where it is paused.
    pub is_new: bool,
    /// Nobody is asked whether it fits.
    pub is_sure: bool,
    /// What its page said that it does. The person said yes to that, and to nothing else.
    pub uses: Uses,
    pub said: Said,
    /// What was typed or picked, for the [`Act`] that says so.
    pub typed: Line,
    /// The byte or the row from which on there has to be something at hand.
    pub look: u32,
}

impl Work {
    /// It looks at the card, which [`look`](crate::look) does.
    pub const fn looks(&self) -> bool {
        match self {
            // The page of a script says what it uses, and a program did not read that.
            Self::Run(run) => run.is_new && run.uses.0 == Uses::ALL.0,
            // Nobody says what the line uses.
            Self::Try { .. } => true,
            Self::List { .. }
            | Self::Read { .. }
            | Self::Find { .. }
            | Self::Copy { .. }
            | Self::Paths { .. }
            | Self::Check { .. } => true,
            Self::Printed { .. } | Self::End => false,
        }
    }

    /// The [engine](crate::engine) does it. One that also [looks](Self::looks) does that before.
    pub const fn runs(&self) -> bool {
        matches!(self, Self::Check { .. } | Self::Run(_) | Self::Try { .. }) || !self.looks()
    }
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::List { .. }
            | Self::Read { .. }
            | Self::Find { .. }
            | Self::Printed { .. }
            | Self::Paths { .. }
            | Self::Check { .. }
            | Self::End => Effect::Reads,
            Self::Run(Run { uses, .. }) | Self::Try { uses, .. } if uses.need_yes() => Effect::Sends,
            Self::Run(_) | Self::Try { .. } | Self::Copy { .. } => Effect::Changes,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::List { .. }
            | Self::Read { .. }
            | Self::Find { .. }
            | Self::Printed { .. }
            | Self::End
            | Self::Run(_)
            | Self::Try { .. }
            | Self::Copy { .. }
            | Self::Paths { .. }
            | Self::Check { .. } => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::List { .. } => "scripts.list",
            Self::Read { .. } | Self::Find { .. } => "script.read",
            Self::Check { .. } => "script.check",
            Self::Paths { .. } => "script.list",
            Self::Copy { .. } => "script.copy",
            Self::Printed { .. } => "script.output",
            Self::End => "script.end",
            Self::Run(_) => "script.run",
            Self::Try { .. } => "script.try",
        }
    }

    fn becomes(&self, next: &Self) -> bool {
        match (self, next) {
            (Self::Run(now), Self::Run(next)) => now.turn == next.turn && now.path == next.path,
            _ => false,
        }
    }

    /// The page of a script says all that it sends, and what it does not say ends the script.
    fn has_one_yes(&self) -> bool {
        matches!(self, Self::Run(_))
    }
}

/// The last things that the person did on a screen of a script.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Said {
    last: [Option<Act>; Self::KEPT],
    count: u32,
}

impl Said {
    /// Whoever runs the script looks many times between two keys.
    const KEPT: usize = 8;

    pub fn push(&mut self, act: Act) {
        self.last[self.count as usize % Self::KEPT] = Some(act);
        self.count = self.count.wrapping_add(1);
    }

    /// Whether there is something after the first `heard`.
    pub const fn has_more(&self, heard: u32) -> bool {
        self.count != heard
    }

    /// The one that came after the first `heard`, which is counted on. Of too many only the last ones are there.
    pub fn next(&self, heard: &mut u32) -> Option<Act> {
        let new = self.count.wrapping_sub(*heard).min(Self::KEPT as u32);
        let at = self.count.wrapping_sub(new);
        *heard = if new == 0 { self.count } else { at.wrapping_add(1) };
        self.last[at as usize % Self::KEPT].filter(|_| new > 0)
    }
}

/// What a person does on a screen of a script.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Act {
    /// On this row of a list.
    Row(u32, Press),
    /// This row has this one of its values now.
    Value(u32, u32),
    /// On a drawing or a panel, as the picture lies.
    Key(Key, Press),
    Answer(Side),
    Number(i32),
    /// What was typed is in [`Run::typed`].
    Typed,
    /// The same for the path that was picked, or there is none.
    Picked(bool),
    /// "Screen before".
    Before,
    /// "Run anyway".
    Anyway,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Press {
    /// The key is down, and stays down until [`Press::Up`].
    Down,
    Up,
    /// Down and up again.
    Tap,
    /// It is down for so long that it is no tap any more.
    Hold,
    /// An arrow that is still down.
    Repeat,
}

/// Which of three answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Side {
    Left,
    Center,
    Right,
}

/// What a file in one of the folders is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Sort {
    /// It types on a computer.
    Types,
    Program,
    Folder,
}

#[derive(Clone, PartialEq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the texts in")]
pub enum Found {
    /// This one is first, wherever it is. It is paused, or it ran last.
    First {
        path: Line,
        is_paused: bool,
    },
    Entry {
        name: Line,
        sort: Sort,
    },
    /// The script that is open, and what it can do.
    Script(Uses),
    /// A script is paused, and has to end before another one runs.
    Paused {
        path: Line,
        hears_back: bool,
    },
    /// A piece of the text, after the ones before.
    Text(Piece),
    /// All the pieces are there. They are the text from this byte on, and the whole has so many.
    TextEnds {
        from: u32,
        whole: u32,
    },
    /// The line that was asked for begins with this byte.
    LineAt(u32),
    /// The script has another screen, or this one is not as it was.
    Shows(Shows),
    /// A row of that screen.
    Row(u32, ListRow),
    /// Dots of that screen, from this byte on.
    Dots(u16, [u8; DOTS]),
    /// The script listens to "Screen before".
    HearsBack,
    /// The person has to pick a file with this end, or any with "*".
    Picks {
        folder: Line,
        files: Text<32>,
    },
    /// It is made for another version, or needs what is not here.
    DoesNotFit(Fits),
    /// It ran to its end, or was ended at this line.
    Ended {
        line: u32,
        has_printed: bool,
    },
    Wrong(Wrong),
    /// The new file is there.
    Copied(Line),
    Listed(Listed),
    Checked(Checked),
}

/// A part of a folder, as a program gets it.
#[derive(Clone, PartialEq, Debug, Default, Stays)]
pub struct Listed {
    /// One to a line.
    paths: Text<400>,
    /// How many there were up to here, or 0 when that is all of them.
    pub next: u32,
    /// The script that is paused, wherever it is.
    pub paused: Way,
}

impl Listed {
    /// Says whether there was room.
    pub fn push(&mut self, folder: &str, name: &str, is_folder: bool) -> bool {
        let mut with = self.paths.clone();
        let is_whole = writeln!(with, "{folder}/{name}{}", if is_folder { "/" } else { "" }).is_ok();
        if is_whole {
            self.paths = with;
        }
        // One that no answer has room for would be in the way of all that come after it.
        is_whole || self.paths.as_str().is_empty()
    }

    pub fn paths(&self) -> &str {
        self.paths.as_str()
    }
}

/// What was found about a script without running it.
#[derive(Clone, PartialEq, Debug, Stays)]
pub struct Checked {
    pub uses: Uses,
    pub is_paused: bool,
    /// Nobody could look while another one is paused.
    pub is_read: bool,
    /// The first line that makes no sense, or 0, and what is wrong there.
    pub line: u32,
    pub about: Short,
}

/// What a script can do outside of its own screens. A set of these.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Uses(u16);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Use {
    Typing,
    Beacon,
    /// It sends below 1 GHz.
    Radio,
    /// It only hears what others send there.
    Listening,
    /// 5 V on the pins.
    Power,
    Files,
    Drive,
    Pins,
    /// Something whose name the script works out, or that is in another file.
    Unsaid,
}

impl Use {
    /// The one that a person has to know first is first.
    pub const ALL: [Self; 9] = [
        Self::Typing,
        Self::Radio,
        Self::Beacon,
        Self::Power,
        Self::Unsaid,
        Self::Files,
        Self::Drive,
        Self::Pins,
        Self::Listening,
    ];

    /// What a module can do, if that is anything to say.
    pub fn of(module: &str) -> Option<Self> {
        Some(match module {
            "badusb" => Self::Typing,
            "blebeacon" => Self::Beacon,
            "subghz" => Self::Listening,
            "storage" => Self::Files,
            "usbdisk" => Self::Drive,
            "gpio" | "serial" | "i2c" | "spi" => Self::Pins,
            _ => return None,
        })
    }

    /// Whether something outside of the device feels it: a computer, the air, or what is on the pins.
    pub const fn needs_yes(self) -> bool {
        matches!(self, Self::Typing | Self::Beacon | Self::Radio | Self::Power | Self::Drive | Self::Pins)
    }
}

impl Uses {
    #[must_use]
    pub const fn with(self, one: Use) -> Self {
        Self(self.0 | 1 << one as u16)
    }

    /// All that can be said of one.
    pub const ALL: Self = Self(u16::MAX);

    /// It opens a disk image. Its page does not say that, because it says that the script uses files.
    const IMAGE: u16 = 1 << 15;

    /// All of it but for an image, which takes more memory than all of the rest.
    pub const MOST: Self = Self(!Self::IMAGE);

    #[must_use]
    pub const fn with_image(self) -> Self {
        Self(self.0 | Self::IMAGE)
    }

    pub const fn opens_image(self) -> bool {
        self.0 & Self::IMAGE != 0
    }

    #[must_use]
    pub const fn and(self, others: Self) -> Self {
        Self(self.0 | others.0)
    }

    /// Whether somebody outside hears of it, so that nobody runs it but a person who read that.
    pub fn need_yes(self) -> bool {
        Use::ALL.into_iter().any(|one| one.needs_yes() && self.have(one))
    }

    pub const fn have(self, one: Use) -> bool {
        self.0 & 1 << one as u16 != 0
    }

    pub fn have_any(self, some: &[Use]) -> bool {
        some.iter().any(|one| self.have(*one))
    }
}

/// How a script and this version of the interface are to each other.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Fits {
    /// It wants this version, and ours is lower.
    Newer(u32, u32),
    /// It wants this one, which was before ours.
    Older(u32, u32),
    /// It needs this feature.
    Lacks(Short),
}

/// What a script puts on the display.
#[derive(Clone, PartialEq, Debug, Stays)]
pub struct Shows {
    /// Another number for each of its screens.
    pub view: u32,
    pub title: Short,
    pub what: Screen,
}

#[derive(Clone, PartialEq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the text in")]
pub enum Screen {
    /// The page with what it printed.
    Printed,
    /// So many rows, which come as [`Found::Row`].
    List(ListOf, u32),
    Text {
        starts: Line,
        /// In letters. The most is never less than what it starts with.
        least: u16,
        most: u16,
        /// The first letter takes the place of what is there.
        clears: bool,
        /// Also what no name of a file takes.
        is_free: bool,
    },
    Bytes {
        starts: [u8; BYTES],
        count: u8,
    },
    Number {
        starts: i32,
        least: i32,
        most: i32,
    },
    /// Its answers, in the order of [`Side`]. The text comes as [`Found::Text`].
    Question([Text<24>; 3]),
    Message,
    Wait,
    Empty,
    Page {
        is_even: bool,
        at_end: bool,
    },
    /// 128 by 64 dots, which come as [`Found::Dots`].
    Drawing,
    /// 64 by 128.
    Panel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum ListOf {
    Rows,
    Menu,
    Buttons,
    Values,
}

#[derive(Clone, PartialEq, Debug, Default, Stays)]
pub struct ListRow {
    pub name: Text<48>,
    /// Of a list of values, and which one it is of so many.
    pub value: Text<32>,
    pub at: u32,
    pub values: u32,
    pub icon: Option<Small>,
    /// A line is between it and the row before, which is a button of another kind.
    pub is_apart: bool,
}

/// A picture beside a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Small {
    pub width: u8,
    pub height: u8,
    pub bits: [u8; Self::MOST / 8 * Self::MOST],
}

impl Small {
    pub const MOST: usize = 16;
}

/// Why a script stopped, as the details say it.
#[derive(Clone, PartialEq, Debug, Stays)]
pub struct Wrong {
    pub why: Fault,
    /// What it is about: a name, a text, the piece of the file. Of what the script threw, all of it.
    pub about: Text<96>,
    pub at: Spot,
    /// Who called that place, the nearest first.
    pub callers: [Spot; Self::CALLERS],
    /// The line of the script that was opened, when the mistake is in a file that it loaded. 0 when there is none.
    pub line: u32,
    /// Before the first line ran.
    pub is_early: bool,
    /// How many bytes it had left.
    pub room: u32,
    pub has_printed: bool,
}

impl Wrong {
    pub const CALLERS: usize = 7;

    /// This reason, and nothing of where it was.
    pub fn of(why: Fault) -> Self {
        let (at, callers) = Default::default();
        Self { why, about: Text::EMPTY, at, callers, line: 0, is_early: false, room: 0, has_printed: false }
    }
}

/// A place in a file, or nowhere when the line is 0.
#[derive(Clone, PartialEq, Debug, Default, Stays)]
pub struct Spot {
    pub line: u32,
    pub file: Text<48>,
}

/// Makes the reasons, and their numbers in a [`Fault::Module`]. Those that need a word more have it above those.
macro_rules! refusals {
    ($($(#[$note:meta])* $name:ident,)*) => {
        /// Why a module stops a script. What it is about is in [`Wrong::about`], unless it is here.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Refusal {
            $($(#[$note])* $name,)*
            WrongLength(u8),
            /// It sent as much as the region allows in an hour. In so many minutes there is some again.
            RegionLimit(u8),
            WrongProperty(Kind),
        }

        const PLAIN: &[Refusal] = &[$(Refusal::$name),*];
    };
}

refusals! {
    NoModule,
    /// Momentum has it and this firmware does not.
    Later,
    NotLoaded,
    Unopened,
    /// Neither "start" nor "end".
    UnknownWord,
    /// Neither "text" nor "hex".
    WrongFont,
    InUse,
    /// The same, and it is known by whom.
    TakenBy,
    /// Neither `setup` nor `init` came before.
    NotSetUp,
    SetUp,
    /// It was started already, or it was not.
    IsOn,
    IsOff,
    Exists,
    CardFull,
    WrongPin,
    /// The radio of Bluetooth did not start.
    NoBluetooth,
    /// No room for one more timer, queue, screen or listener.
    TooMany,
    NotAScreen,
    NoRows,
    NoProperty,
    WrongElement,
    NoPicture,
    BadPicture,
    MissingProperty,
    /// The most letters are fewer than those that are there.
    ShorterThanText,
    TooLong,
    BadProperty,
    /// It sends or types, and its page did not say so before the person started it.
    Unsaid,
    /// A file of the engine is not on the card.
    NoEngineFile,
    /// The person stopped a line of "Try code".
    Stopped,
    /// It has a disk image already, has none, or this is no such file.
    HasImage,
    NoImage,
    BadImage,
    /// It listens, and that has to end before.
    NotIdle,
    /// No radio of this kind goes there.
    OutOfReach,
    /// The region of the device does not allow it, or nobody said which that is.
    NotInRegion,
    NoRegion,
    /// The script asked for the one outside.
    NoOutsideRadio,
    NoRadio,
    /// The file is of something else, says something that nobody here knows, has no such field, or is wrong elsewhere.
    NotASignal,
    UnknownSignal,
    LacksField,
    BadSignal,
    CannotBeSent,
    /// The key or the table of who made the remote is not on the card.
    NoMakerKey,
    SlowCard,
    /// What the script checked with the module `tests` is not so.
    Check,
}

/// What a property can have to be.
const KINDS: [Kind; 6] = [Kind::Text, Kind::Number, Kind::Boolean, Kind::Array, Kind::Object, Kind::Buffer];

/// The numbers from here on have a length or a kind in them.
const LENGTHS: u16 = 0x100;
const PROPERTIES: u16 = 0x200;
const MINUTES: u16 = 0x300;

impl Refusal {
    pub fn fault(self) -> Fault {
        let place = |place: Option<usize>| place.unwrap_or(0) as u16;
        Fault::Module(match self {
            Self::WrongLength(length) => LENGTHS | u16::from(length),
            Self::RegionLimit(minutes) => MINUTES | u16::from(minutes),
            Self::WrongProperty(kind) => PROPERTIES | place(KINDS.iter().position(|one| *one == kind)),
            plain => place(PLAIN.iter().position(|one| *one == plain)),
        })
    }

    /// The one that a fault is, if a module here gave it.
    pub fn of(fault: Fault) -> Option<Self> {
        let Fault::Module(number) = fault else { return None };
        let rest = usize::from(number & 0xff);
        match number & 0xff00 {
            0 => PLAIN.get(rest).copied(),
            LENGTHS => Some(Self::WrongLength(rest as u8)),
            MINUTES => Some(Self::RegionLimit(rest as u8)),
            PROPERTIES => KINDS.get(rest).copied().map(Self::WrongProperty),
            _ => None,
        }
    }
}
