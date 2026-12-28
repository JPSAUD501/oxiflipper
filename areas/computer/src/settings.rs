// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_hid::{Buttons, Name};
use oxiflipper_ports::computer::{Identity, Role, Way};
use oxiflipper_ui::{Both, Choice, Stays, options, options::Number};

use crate::{
    Remote,
    meeting::Program,
    work::{self, Every},
};

options! {
    pub struct Options on "computer.options" {
        pub by: By = By::Automatic => @next_connection crate::CONNECT_BY,
        /// The usual one when it is empty.
        pub name: Text<19> = Text::default() => @next_connection crate::SHOWN_AS,
        /// What the computer is, because the keys of many programs are others on a Mac.
        pub system: System = System::Pc => crate::SYSTEM,
        pub speed: Speed = Speed::Normal => crate::MOUSE_SPEED,
        pub identity: Seen = Seen::Common => @next_connection crate::NAME_ON_USB,
        /// The last remote that was used.
        pub last: Remote = Remote::Slides => Both("Last remote", "Último usado"),
        pub program: Program = Program::Unknown => crate::meeting::PROGRAM,
        pub awake: Awake = Awake::Seconds5 => crate::EVERY,
        /// In minutes, when it is at random.
        pub awake_least: Number<1, 30> = Number::near(1) => crate::AT_LEAST,
        pub awake_most: Number<1, 30> = Number::near(4) => crate::AT_MOST,
        /// Clicks a second.
        pub click_rate: Number<1, 100> = Number::near(1) => crate::A_SECOND,
        pub click_button: Button = Button::Left => crate::BUTTON,
    }
}

impl Options {
    /// What the device is to the computer. A way for this time only comes before the setting.
    pub fn role(&self, this_time: Option<Way>) -> Role {
        let way = match self.by {
            By::Automatic => None,
            By::Cable => Some(Way::Cable),
            By::Bluetooth => Some(Way::Bluetooth),
        };
        let identity = if self.identity == Seen::BadUsb { Identity::BadUsb } else { Identity::Common };
        Role { way: this_time.or(way), name: Name::new(self.name.as_str()), identity }
    }

    /// How often the pointer moves to keep the computer awake.
    pub fn every(&self) -> Every {
        let milliseconds = match self.awake {
            Awake::HalfSecond => 500,
            Awake::Seconds2 => 2_000,
            Awake::Seconds5 => 5_000,
            Awake::Seconds10 => 10_000,
            Awake::Seconds30 => 30_000,
            Awake::Seconds60 => 60_000,
            Awake::Random => {
                // A program may have set them the other way round.
                let [one, other] = [self.awake_least, self.awake_most].map(|minutes| minutes.get() as u32 * 60_000);
                return Every::Between(one.min(other), one.max(other));
            }
        };
        Every::Milliseconds(milliseconds)
    }
}

/// A setting with a few values: each has its key and what the person reads.
macro_rules! choice {
    ($(#[$note:meta])* $name:ident { $($(#[$about:meta])* $value:ident $key:literal $words:expr,)+ }) => {
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
        pub enum $name {
            $($(#[$about])* $value,)+
        }

        impl Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$value),+];

            fn key(self) -> &'static str {
                match self {
                    $(Self::$value => $key,)+
                }
            }

            fn words(self) -> Both {
                match self {
                    $(Self::$value => $words,)+
                }
            }
        }
    };
}

choice! {
    By {
        /// The cable when a computer is on it that no program talks to, and Bluetooth if not.
        Automatic "automatic" Both("Automatic", "Automático"),
        Cable "cable" CABLE,
        Bluetooth "bluetooth" BLUETOOTH,
    }
}

choice! {
    System {
        Pc "pc" Both("Win, Linux", "Win, Linux"),
        Mac "mac" Both("macOS", "macOS"),
    }
}

choice! {
    Speed {
        Slow "slow" Both("Slow", "Lento"),
        Normal "normal" Both("Normal", "Normal"),
        Fast "fast" Both("Fast", "Rápido"),
    }
}

choice! {
    /// Who the computer sees on the cable.
    Seen {
        Common "common" Both("Common", "Comum"),
        BadUsb "badusb" Both("From BadUSB", "Do BadUSB"),
    }
}

choice! {
    Awake {
        HalfSecond "0.5s" Both("0.5\u{a0}s", "0,5\u{a0}s"),
        Seconds2 "2s" Both("2\u{a0}s", "2\u{a0}s"),
        Seconds5 "5s" Both("5\u{a0}s", "5\u{a0}s"),
        Seconds10 "10s" Both("10\u{a0}s", "10\u{a0}s"),
        Seconds30 "30s" Both("30\u{a0}s", "30\u{a0}s"),
        Seconds60 "60s" Both("60\u{a0}s", "60\u{a0}s"),
        Random "random" Both("At random", "Ao acaso"),
    }
}

choice! {
    Button {
        Left "left" Both("Left", "Esquerdo"),
        Middle "middle" Both("Middle", "Do meio"),
        Right "right" Both("Right", "Direito"),
    }
}

pub const CABLE: Both = Both("Cable", "Cabo");
pub const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");

impl Button {
    pub const fn buttons(self) -> Buttons {
        match self {
            Self::Left => Buttons::LEFT,
            Self::Middle => Buttons::MIDDLE,
            Self::Right => Buttons::RIGHT,
        }
    }
}

impl Speed {
    pub const fn of_work(self) -> work::Speed {
        match self {
            Self::Slow => work::Speed::Slow,
            Self::Normal => work::Speed::Normal,
            Self::Fast => work::Speed::Fast,
        }
    }
}

/// The next one, or the one before, and round at the ends.
pub fn turned<C: Choice>(from: C, is_back: bool) -> C {
    let count = C::ALL.len();
    let at = C::ALL.iter().position(|other| *other == from).unwrap_or(0);
    C::ALL[(at + if is_back { count - 1 } else { 1 }) % count]
}
