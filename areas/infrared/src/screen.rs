// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Icon, Key, Keyboard, Line, Scroll, Text};
use oxiflipper_ui::{Both, Choice, Stays, Words};

use crate::{
    Looks, Trouble,
    button::{Button, Kind},
    words,
    work::{Given, How, NAME},
};

#[derive(Stays)]
pub enum Screen {
    Root {
        selected: usize,
        /// So many buttons were learned and not saved, which is one more row. None until somebody counted them.
        waits: Option<usize>,
    },
    Kinds {
        selected: usize,
    },
    /// Before an air conditioner is learned, because each of its signals says all that it is set to.
    SetIt,
    Learn {
        selected: usize,
        sent: Sent,
        /// What was wrong with the last thing that was heard, in the place of the title.
        wrong: Option<Words>,
    },
    /// What a button is called: one that is there already, or the common ones.
    Naming {
        what: Naming,
        selected: usize,
        /// Nobody has to look in the libraries for what it is called.
        is_looked_up: bool,
    },
    Typing {
        what: Naming,
        keyboard: Keyboard,
    },
    /// The name of this button is longer than one that can be typed.
    TooLong {
        at: usize,
    },
    Learned {
        selected: usize,
    },
    /// What a new remote is called.
    Names {
        source: Source,
        selected: usize,
        /// The one that was made for it. It is empty until then.
        made: Line,
        /// Which of the names that we offer have a remote already, a bit for each.
        taken: u8,
        is_ready: bool,
    },
    Writing(Write, Line),
    Done {
        heading: Words,
        body: Words,
        then: Goal,
    },
    Opening {
        then: Goal,
    },
    Pad {
        layer: Layer,
        pressed: Option<Pressed>,
    },
    Keys {
        selected: usize,
        sent: Sent,
    },
    /// Of an air conditioner: the climate that was sent last, or would be the first.
    Climate {
        at: usize,
        pressed: Option<Pressed>,
    },
    Details {
        scroll: Scroll,
    },
    Edit {
        selected: usize,
    },
    EditKeys {
        selected: usize,
    },
    Order {
        selected: usize,
        /// Where the one that is carried was. It is on the selected row now.
        carried: Option<usize>,
    },
    Key {
        at: usize,
        selected: usize,
        is_sending: bool,
        looks: Option<Looks>,
    },
    Carrier {
        at: usize,
        selected: usize,
        now: u32,
    },
    KeyDetails {
        at: usize,
        looks: Option<Looks>,
        scroll: Scroll,
    },
    DeleteKey {
        at: usize,
        selected: usize,
    },
    Universal {
        selected: usize,
    },
    Library {
        selected: usize,
    },
    /// Each signal with this name goes out.
    Trying {
        at: usize,
        /// The first one, and the last that went out.
        from: u32,
        sent: u32,
        /// The last one that a program wants.
        to: Option<u32>,
        models: Models,
    },
    NoneWorked {
        at: usize,
    },
    /// One that may be the one that worked.
    Tried {
        at: usize,
        number: u32,
        selected: usize,
        is_sending: bool,
        models: Models,
    },
    /// What worked is a remote now, which has only some of its buttons.
    SavedSome,
    Options {
        selected: usize,
        /// The person wants to know whether the module is there.
        is_looking: bool,
    },
    /// A program asked for it.
    Sending {
        what: Wanted,
        how: How,
    },
    /// How often is in what the program gets.
    Sent {
        /// Before it was all of them.
        is_stopped: bool,
    },
    Asked(Asked),
    Problem {
        heading: Heading,
        trouble: Trouble,
        before: Goal,
        /// What OK does about it.
        again: Option<Again>,
    },
    /// All that is known of a problem in a file.
    Why {
        trouble: Trouble,
        before: Goal,
        scroll: Scroll,
    },
}

/// The devices that the last signals are of, when the file says it.
#[derive(Clone, Default, Stays)]
pub struct Models {
    now: Line,
    before: Line,
    /// The first signal of each.
    now_from: u32,
    before_from: u32,
    /// Nobody knows it of those after this one, because they did not go out.
    last: u32,
}

impl Models {
    /// From this signal on they are of another one.
    pub fn change(&mut self, name: Line, from: u32) {
        self.before = core::mem::replace(&mut self.now, name);
        self.before_from = core::mem::replace(&mut self.now_from, from);
    }

    pub fn until(&self, last: u32) -> Self {
        Self { last, ..self.clone() }
    }

    pub fn now(&self) -> &str {
        self.now.as_str()
    }

    pub fn of(&self, number: u32) -> &str {
        if number > self.last || number < self.before_from {
            ""
        } else if number < self.now_from {
            self.before.as_str()
        } else {
            self.now.as_str()
        }
    }
}

/// A row of the question whether a signal worked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TriedRow {
    Test,
    Save,
    GoOn,
    /// Which one it is, for whoever pressed a moment too late.
    Signal,
}

impl TriedRow {
    pub const ALL: [Self; 4] = [Self::Test, Self::Save, Self::GoOn, Self::Signal];
}

/// What a program wants to send.
#[derive(Clone, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the lengths in")]
pub enum Wanted {
    /// The button of the remote that is open.
    Named(Text<NAME>),
    Given(Given),
}

/// What a program asked for that has no other screen.
#[derive(Stays)]
pub enum Asked {
    List {
        name: Text<NAME>,
        from: u32,
    },
    Libraries {
        from: u32,
    },
    /// What [`Keys::Asked`](crate::keys::Keys) says, with the revision that the program read.
    Edit(u32),
}

#[derive(Clone, Stays)]
pub enum Heading {
    Words(Words),
    /// The number of the button that cannot be sent, from 0. OK learns it again.
    Damaged(usize),
}

/// What did not work, to do it again.
#[derive(Clone, Stays)]
pub enum Again {
    Save(Write, Line),
    /// The button of a remote that a key sends once.
    Send {
        key: Key,
        at: usize,
    },
    /// This name is taken, so the person types another.
    Name(Naming, Line),
}

/// A screen to go to, with nothing on it that would be lost.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Goal {
    Leave,
    Root(usize),
    Kinds,
    Learn,
    Learned,
    /// The remote itself: its pad, its climates or all of its buttons.
    Remote,
    /// The buttons that the remote lacks, to learn them.
    Rest,
    Keys(usize),
    Details,
    Edit(usize),
    EditKeys(usize),
    Order(usize),
    Key(usize),
    Universal(usize),
    Library(usize),
    Options(usize),
    Tried {
        at: usize,
        number: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Sent {
    Nothing,
    Now,
    Done,
}

/// What gets a name.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Naming {
    /// A button that was just heard, and that nobody asked for.
    New(usize),
    /// One of a remote that is saved.
    Key(usize),
    Remote(Source),
}

/// What a new remote is made of.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Source {
    Learned,
    /// What worked in a library: the button, and the number of its signal.
    Library {
        at: usize,
        number: u32,
    },
}

/// What is being saved. The name goes beside it, when there is one.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Write {
    New(Source),
    /// What was learned, in the remote that it is for.
    Learned,
    Rename {
        at: usize,
    },
    Delete {
        at: usize,
    },
    Move {
        from: usize,
        to: usize,
    },
    Carrier {
        at: usize,
        frequency: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Layer {
    First,
    More,
    Arrows,
}

impl Choice for Layer {
    const ALL: &'static [Self] = &[Self::First, Self::More, Self::Arrows];

    fn key(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::More => "more",
            Self::Arrows => "arrows",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::First => Both("First", "Primeiras"),
            Self::More => words::MORE,
            Self::Arrows => words::ARROWS,
        }
    }
}

/// What was sent last of the remote that is open.
#[derive(Clone, Copy, Default, Stays)]
pub struct Used {
    pub button: Option<usize>,
    pub climate: Option<usize>,
}

/// The key that was just used, and what of the remote it sends.
#[derive(Clone, Copy, Stays)]
pub struct Pressed {
    pub key: Key,
    pub at: usize,
    /// OK, which sends for as long as it is down.
    pub is_held: bool,
}

/// What a key of the pad does.
#[derive(Clone, Copy)]
pub enum Does {
    Sends {
        at: usize,
        repeats: bool,
    },
    Shows(Layer),
    /// The list of all buttons.
    ShowsAll,
}

/// Two buttons that go on two keys that belong together: up and down, or left and right.
pub const VERTICAL: [[Button; 2]; 3] = [
    [Button::VolumeUp, Button::VolumeDown],
    [Button::LightUp, Button::LightDown],
    [Button::SpeedUp, Button::SpeedDown],
];
pub const HORIZONTAL: [[Button; 2]; 3] =
    [[Button::ChannelDown, Button::ChannelUp], [Button::Previous, Button::Next], [Button::TurnOff, Button::TurnOn]];
pub const SECOND: [[Button; 2]; 3] =
    [[Button::Mute, Button::Input], [Button::Play, Button::Pause], [Button::Swing, Button::Timer]];

/// A row of the menu of one button.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyRow {
    Send,
    Learn,
    Carrier,
    Rename,
    Details,
    Delete,
}

/// A row of the menu of a remote. What most people come for is at the top.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditRow {
    Add,
    Rename,
    Favorite,
    Button,
    Order,
    Place,
    Delete,
}

impl EditRow {
    pub const ALL: [Self; 7] =
        [Self::Add, Self::Rename, Self::Favorite, Self::Button, Self::Order, Self::Place, Self::Delete];

    /// The menu, back on this row.
    pub const fn goal(self) -> Goal {
        Goal::Edit(self as usize)
    }
}

/// A row of the list of all buttons.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeysRow {
    Button(usize),
    /// It only says that there is more.
    NotAll,
    Add,
    Details,
}

/// A list of the signals of many devices, which comes with the firmware.
pub struct Library {
    pub file: &'static str,
    pub words: Both,
    pub icon: Icon,
    pub kind: Kind,
}

pub const LIBRARIES: [Library; 9] = {
    const fn library(file: &'static str, words: Both, kind: Kind) -> Library {
        Library { file, words, icon: kind.icon(), kind }
    }
    [
        library("tv.ir", Both("TV", "TV"), Kind::Tv),
        library("projectors.ir", Both("Projector", "Projetor"), Kind::Projector),
        library("audio.ir", Both("Sound", "Som"), Kind::Sound),
        library("ac.ir", Both("Air cond.", "Ar-condic."), Kind::Air),
        library("leds.ir", Both("LED lights", "Luz LED"), Kind::Lights),
        library("fans.ir", Both("Fan", "Ventilador"), Kind::Fan),
        library("bluray_dvd.ir", Both("Blu-ray", "Blu-ray"), Kind::Player),
        Library { file: "monitor.ir", words: Both("Monitor", "Monitor"), icon: Icon::Computer, kind: Kind::Any },
        Library { file: "digital_sign.ir", words: Both("Sign", "Letreiro"), icon: Icon::Eye, kind: Kind::Any },
    ]
};

/// Those that remotes use, in hertz.
pub const CARRIERS: [u32; 6] = [30_000, 33_000, 36_000, 38_000, 40_000, 56_000];

/// How many rows the first screen has, and the place of what waits to be saved.
pub const ROOT: usize = 4;
/// How many answers there are to a question about one button.
pub const ANSWERS: usize = 2;
/// How many settings there are.
pub const OPTIONS: usize = 4;
