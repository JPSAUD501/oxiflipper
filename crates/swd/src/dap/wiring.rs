// SPDX-License-Identifier: GPL-3.0-only

//! Which pins DAP Link lets a person choose. They are numbers on the header of the Flipper.

/// Where the clock and the data of SWD are, which are TCK and TMS of JTAG.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WirePins {
    /// 2 and 3, which are A7 and A6.
    #[default]
    Free,
    /// 10 and 12, SWC and SIO, where the Flipper is debugged itself. As long as these are in use it cannot be.
    Own,
}

impl WirePins {
    pub const ALL: [Self; 2] = [Self::Free, Self::Own];

    pub const fn clock(self) -> u8 {
        match self {
            Self::Free => 2,
            Self::Own => 10,
        }
    }

    pub const fn data(self) -> u8 {
        match self {
            Self::Free => 3,
            Self::Own => 12,
        }
    }
}

/// The others stay where they are: A4, B3 and B2.
pub const RESET: u8 = 4;
pub const TDO: u8 = 5;
pub const TDI: u8 = 6;

/// Where the serial line is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LinePins {
    /// 13 and 14, TX and RX.
    Main,
    /// 15 and 16, C1 and C0.
    #[default]
    Second,
}

impl LinePins {
    pub const ALL: [Self; 2] = [Self::Main, Self::Second];

    /// What the Flipper sends on, and what it listens on. The two can be exchanged without touching a wire.
    pub const fn send_and_receive(self, is_swapped: bool) -> (u8, u8) {
        match (self, is_swapped) {
            (Self::Main, false) => (13, 14),
            (Self::Main, true) => (14, 13),
            (Self::Second, false) => (15, 16),
            (Self::Second, true) => (16, 15),
        }
    }
}
