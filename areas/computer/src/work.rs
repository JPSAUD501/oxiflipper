// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, as values.

use oxiflipper_design::{Line, Text};
use oxiflipper_hid::{Buttons, Key, Media, Modifiers, Name};
use oxiflipper_ports::computer::{Down, Role, State};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::{Needs, Stays};

use crate::{meeting::Program, settings::System};

/// Of a file of its folder, without the end, or of one that the firmware has: "pt-BR".
pub type LayoutName = Text<48>;

#[derive(Clone, PartialEq, Debug, Stays)]
pub struct Work {
    pub role: Role,
    pub does: Does,
}

#[derive(Clone, PartialEq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the text in")]
pub enum Does {
    /// Only gives [`Found::Known`]. Nobody sees the device for it.
    Asks,
    /// Only gives [`Found::Now`], with these from the options. Nobody sees the device for it.
    Looks {
        program: Program,
        system: System,
    },
    /// Is there for a computer and tells how that goes, for as long as the screen is on. It presses nothing.
    Waits {
        keeps: Keeps,
    },
    /// The same until a computer is there. It wakes one that sleeps.
    Connects,
    /// Presses this and lets go of it, so many times.
    Taps {
        press: Press,
        keeps: Keeps,
        hold_ms: u32,
        times: u32,
    },
    /// For so long, or with 0 for as long as the key is down.
    Holds {
        press: Press,
        keeps: Keeps,
        how: Held,
        for_ms: u32,
    },
    /// It is down when this is over, and only the next work lets go of it.
    Puts(Keeps),
    /// The pointer, while the arrows are down.
    Moves {
        along: Along,
        speed: Speed,
        keeps: Keeps,
    },
    /// The wheel, up when it is more than 0.
    Rolls(i8),
    /// For an app of short videos on a phone.
    Swipes {
        with: Finger,
        /// The pointer is not over the video yet.
        centers: bool,
    },
    Clicks {
        button: Buttons,
        rate: u8,
        most: Most,
    },
    /// Moves the pointer now and then, so that the computer does not sleep.
    Stirs {
        every: Every,
        most_ms: u32,
    },
    Types {
        text: Typed,
        gap_ms: u32,
        /// The one of the settings when it is empty.
        layout: LayoutName,
    },
    Points {
        x: i32,
        y: i32,
        wheel: i32,
        buttons: Buttons,
        then: Then,
    },
    /// Waits until the device is no keyboard any more, now that no other work has the link.
    Leaves,
}

/// A text, or the file that has it.
#[derive(Clone, PartialEq, Debug, Stays)]
pub enum Typed {
    Text(Line),
    File(Text<64>),
}

/// What stays down before and after a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Keeps {
    These {
        modifiers: Modifiers,
        buttons: Buttons,
    },
    /// Whatever is down now, for a program, which knows what it left down.
    All,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Press {
    Keys(Modifiers, Key),
    Media(Media),
    Buttons(Buttons),
    /// More than one, for a program.
    All(Down),
    /// Whatever writes it on the computer of the person, with these beside it.
    Sign(Modifiers, char),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Held {
    /// It stays down.
    Down,
    /// It is pressed when the key goes down and once more when it comes up, for a program that only turns its microphone
    /// on and off.
    Twice,
}

/// Where the pointer goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Along {
    /// -1, 0 or 1.
    pub right: i8,
    pub down: i8,
    /// For how many milliseconds it is on its way already, because another arrow came or went.
    pub for_ms: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Finger {
    Up,
    Down,
    Taps(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Speed {
    Slow,
    Normal,
    Fast,
}

/// How long it goes on when nobody stops it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Most {
    NoEnd,
    Times(u32),
    Milliseconds(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Every {
    Milliseconds(u32),
    /// Another time after each move, from this many milliseconds to this many.
    Between(u32, u32),
}

/// What becomes of the buttons of a program.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Then {
    Nothing,
    Click,
    Twice,
    Down,
    Up,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Found {
    Known(Known),
    State(State),
    Now(Now),
    /// Something that was to stay down is not any more: another screen came over this one.
    LetGo,
}

/// What only the rest of the device knows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Known {
    /// The one that the other side sees by Bluetooth.
    pub name: Name<19>,
    /// The one that it has until the person chooses another.
    pub usual: Name<19>,
    /// A bit for each sign that the keyboard of the computer has.
    pub signs: u128,
}

/// How the device is as a keyboard right now, and what the person says about the computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Now {
    pub state: Option<State>,
    pub name: Name<19>,
    pub program: Program,
    pub system: System,
}

impl Keeps {
    pub const NOTHING: Self = Self::keys(Modifiers::NONE);

    pub const fn keys(modifiers: Modifiers) -> Self {
        Self::These { modifiers, buttons: Buttons::NONE }
    }

    pub const fn buttons(buttons: Buttons) -> Self {
        Self::These { modifiers: Modifiers::NONE, buttons }
    }
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self.does {
            Does::Asks | Does::Looks { .. } => Effect::Reads,
            Does::Waits { .. } => Effect::Listens,
            _ => Effect::Sends,
        }
    }

    fn needs(&self) -> Needs {
        match self.does {
            Does::Asks
            | Does::Looks { .. }
            | Does::Waits { .. }
            | Does::Connects
            | Does::Taps { .. }
            | Does::Holds { .. } => Needs::NOTHING,
            Does::Puts(_) | Does::Moves { .. } | Does::Rolls(_) | Does::Swipes { .. } | Does::Points { .. } => {
                Needs::NOTHING
            }
            Does::Clicks { .. } | Does::Stirs { .. } | Does::Types { .. } | Does::Leaves => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self.does {
            Does::Asks | Does::Looks { .. } => "computer.read",
            Does::Waits { .. } | Does::Connects => "computer.connect",
            Does::Taps { .. } | Does::Holds { .. } => "computer.press",
            Does::Puts(_) | Does::Moves { .. } | Does::Rolls(_) | Does::Swipes { .. } | Does::Points { .. } => {
                "computer.point"
            }
            Does::Clicks { .. } => "computer.click",
            Does::Stirs { .. } => "computer.keep_awake",
            Does::Types { .. } => "computer.type",
            Does::Leaves => "computer.leave",
        }
    }
}
