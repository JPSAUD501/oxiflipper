// SPDX-License-Identifier: GPL-3.0-only

/// How many blocks of focus there are before the long break.
pub const BLOCKS: u8 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Focus,
    ShortBreak,
    LongBreak,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Focus, Self::ShortBreak, Self::LongBreak];
}

/// A place in the cycle: a block of focus and a short break three times, and then one more block and the long break.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Stage(u8);

impl Stage {
    pub const fn new(place: u8) -> Self {
        Self(place % (2 * BLOCKS))
    }

    pub const fn place(self) -> u8 {
        self.0
    }

    pub const fn kind(self) -> Kind {
        match self.0 {
            place if place % 2 == 0 => Kind::Focus,
            place if place + 1 == 2 * BLOCKS => Kind::LongBreak,
            _ => Kind::ShortBreak,
        }
    }

    /// Which block of focus this is, or the one before this break, from 1 on.
    pub const fn block(self) -> u8 {
        self.0 / 2 + 1
    }

    pub const fn next(self) -> Self {
        Self::new(self.0 + 1)
    }
}
