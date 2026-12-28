// SPDX-License-Identifier: GPL-3.0-only

//! The LP5562, which feeds the light of three colors and the one behind the display.

use oxiflipper_design::Color;

pub const ADDRESS: u8 = 0x30;

/// How long it takes to be ready after the last of [`START`], in milliseconds. It asks for 488 µs.
pub const READY_AFTER: u64 = 1;

/// A register and its value.
pub type Write = [u8; 2];

/// Back to how it starts, with every light off. It may be gone before it says that it heard this.
pub const RESET: Write = [0x0d, 0xff];

pub const START: [Write; 7] = [
    // The most current for each one, in tenths of a milliampere: red, green, blue, and the display.
    [0x07, 50],
    [0x06, 50],
    [0x05, 50],
    [0x0f, 150],
    // On its own clock, saving power, and blinking too fast to be seen or heard.
    [0x08, 0b0110_0001],
    // Each light goes by its register, until an engine of the part has something to do: see `engine`.
    [0x70, 0],
    // On, with steps of brightness that look even to the eye.
    [0x00, 0b1100_0000],
];

/// White and blue, half a second each, for ever and without a program of ours: the part goes on with it by itself, while
/// ST's bootloader has the chip too. It takes [`START`] before, and [`BY_REGISTER`](crate::engine::BY_REGISTER) ends it.
/// Blue stays on, and the first of the small programs turns red and green on and off (**Read** in `lp5562_execute_blink`
/// of upstream's `lib/drivers/lp5562.c`). Between two of these the part wants 0.1 ms, which is less than one takes at
/// 100 kHz.
pub const RECOVERY: [Write; 17] = [
    // The program is only taken while it does not run.
    [0x01, 0b01_0000],
    // On, and 31 steps of 15.6 ms.
    [0x10, 0x40],
    [0x11, 0xff],
    [0x12, 0x5f],
    [0x13, 0x00],
    // Off, for as long.
    [0x14, 0x40],
    [0x15, 0x00],
    [0x16, 0x5f],
    [0x17, 0x00],
    // From the start.
    [0x18, 0x00],
    [0x19, 0x00],
    [0x01, 0b10_0000],
    [0x04, 0],
    [0x03, 0],
    [0x02, 0xff],
    // Red and green go by the program, and the others by their registers.
    [0x70, 0b0001_0100],
    [0x00, 0b1110_0000],
];

/// How much red, green and blue there is in each color.
pub const fn mix(color: Color) -> [u8; 3] {
    match color {
        Color::Green => [0, 255, 0],
        Color::Red => [255, 0, 0],
        Color::Blue => [0, 0, 255],
        Color::Purple => [255, 0, 255],
        // Assumed: nobody has seen it yet. With as much green as red it is yellow.
        Color::Amber => [255, 170, 0],
        Color::White => [255, 255, 255],
    }
}

/// `strength` is how bright the person wants it, from 0 to 100.
pub fn color(color: Option<Color>, strength: u8) -> [Write; 3] {
    mixed(color.map_or([0; 3], mix), strength)
}

/// The same for so much red, green and blue.
pub fn mixed(parts: [u8; 3], strength: u8) -> [Write; 3] {
    let [red, green, blue] = parts.map(|part| (u16::from(part) * u16::from(strength.min(100)) / 100) as u8);
    [[0x04, red], [0x03, green], [0x02, blue]]
}

/// Where the color and the display are, for who reads back what the part has.
pub const COLOR: u8 = 0x02;
pub const DISPLAY: u8 = 0x0e;
/// Which light goes by which engine.
pub const MAP: u8 = 0x70;

/// How bright the display is, from 0 to 255.
pub const fn display(level: u8) -> Write {
    [DISPLAY, level]
}

/// How the light of the display gets to another brightness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Up from dark, or while it goes on and off: whoever waits for it sees something at once.
    Quick,
    /// Out, when nobody used a key for a while. Who still looks sees it go, and has the time to press one.
    Slow,
}

impl Way {
    /// How often the display takes a step, in milliseconds.
    pub const STEP: u64 = 10;

    /// The next step. From dark to full it takes 100 ms, and 640 ms to go out slowly.
    pub fn towards(self, level: u8, end: u8) -> u8 {
        let step = match self {
            Self::Quick => 26,
            Self::Slow => 4,
        };
        end.clamp(level.saturating_sub(step), level.saturating_add(step))
    }
}
