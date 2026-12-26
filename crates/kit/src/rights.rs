// SPDX-License-Identifier: GPL-3.0-only

/// What an app may do besides showing something and keeping files in a folder of its own. The person reads this before the
/// app opens for the first time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Right {
    /// Types on a computer or a phone.
    Keyboard,
    /// Reads every file on the card.
    AllFiles,
    /// Changes and deletes files that are not its own.
    Write,
    /// Gives signals and power on the pins, and talks to the chips on them.
    Pins,
    /// Listens to a radio or to infrared. This never lets it send: each signal takes a key that the person presses.
    Radio,
    /// Reads cards and keys that are held to the device.
    Card,
    /// Talks to the internet through a phone or a computer.
    Internet,
    /// Is something else than a keyboard to a computer or a phone: a disk, a serial port, an accessory of its own.
    Accessory,
    /// Answers commands in the terminal.
    Terminal,
    /// Reads which device this is, out of all that there are.
    Identity,
    /// Lets a program control the device over a wire or a radio of the app. The person is asked for each program besides.
    Remote,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Rights(u16);

impl Right {
    /// In the order in which a person reads them.
    pub const ALL: [Self; 11] = [
        Self::Keyboard,
        Self::AllFiles,
        Self::Write,
        Self::Pins,
        Self::Radio,
        Self::Card,
        Self::Internet,
        Self::Accessory,
        Self::Terminal,
        Self::Identity,
        Self::Remote,
    ];

    /// Packages have these numbers, so they never change.
    const fn bit(self) -> u16 {
        match self {
            Self::Keyboard => 1 << 0,
            Self::AllFiles => 1 << 1,
            Self::Write => 1 << 2,
            Self::Pins => 1 << 3,
            Self::Radio => 1 << 4,
            Self::Card => 1 << 5,
            Self::Internet => 1 << 6,
            Self::Accessory => 1 << 7,
            Self::Terminal => 1 << 8,
            Self::Identity => 1 << 9,
            Self::Remote => 1 << 10,
        }
    }
}

impl Rights {
    pub const NONE: Self = Self(0);

    pub const fn with(self, right: Right) -> Self {
        Self(self.0 | right.bit())
    }

    pub const fn has(self, right: Right) -> bool {
        self.0 & right.bit() != 0
    }

    /// Whether the other one has all that this has.
    pub const fn is_within(self, other: Self) -> bool {
        self.0 & !other.0 == 0
    }

    /// What is in both.
    pub const fn and(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub const fn bits(self) -> u16 {
        self.0
    }

    /// None when there is a right among them that is not known here.
    pub fn from_bits(bits: u16) -> Option<Self> {
        let known = Right::ALL.into_iter().fold(Self::NONE, Self::with);
        Self(bits).is_within(known).then_some(Self(bits))
    }

    pub fn iter(self) -> impl Iterator<Item = Right> {
        Right::ALL.into_iter().filter(move |right| self.has(*right))
    }
}
