// SPDX-License-Identifier: GPL-3.0-only

//! How a board that is plugged into the Flipper is started again, and brought into the program of its ROM.
//!
//! The official Wi-Fi board follows the two lines that a serial adapter has for this. The Multi Fucc and the boards with a
//! Xiao have their boot pin on the header, and start again when they lose their power. The steps of [`enter`](ENTER) do for
//! all of them. A board with none of this is brought there by hand: hold BOOT, tap RESET.

/// What to do, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// The pins 7 (PC3) and 15 (PC1) of the header, high or low.
    Dtr(bool),
    /// The pins 6 (PB2) and 16 (PC0).
    Rts(bool),
    /// The pin 10 (SWCLK), or nothing on it.
    Boot(Option<bool>),
    /// The 5 V of the header.
    Power(bool),
    /// Milliseconds.
    Wait(u16),
}

/// Takes the lines, before either of the other two.
pub const TAKE: [Act; 3] = [Act::Dtr(false), Act::Rts(false), Act::Boot(Some(true))];

/// Starts the board again.
pub const RESET: [Act; 3] = [Act::Dtr(true), Act::Wait(100), Act::Dtr(false)];

/// Starts it in the program of its ROM.
pub const ENTER: [Act; 12] = [
    Act::Boot(Some(false)),
    Act::Power(false),
    Act::Wait(1000),
    Act::Power(true),
    Act::Boot(None),
    Act::Wait(1000),
    Act::Dtr(true),
    Act::Wait(100),
    Act::Rts(true),
    Act::Dtr(false),
    Act::Wait(50),
    Act::Rts(false),
];
