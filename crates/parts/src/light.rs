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
    // Each light goes by its register, and none by the small programs that the part can run.
    [0x70, 0],
    // On, with steps of brightness that look even to the eye.
    [0x00, 0b1100_0000],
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
/// Which light goes by which small program.
pub const MAP: u8 = 0x70;

/// What makes the part blink by itself, ten times a second for 10 ms, as upstream does it in `lp5562_execute_blink`. The
/// first lets a program in, which takes 0.1 ms, and the last runs it.
pub fn blink(parts: [u8; 3]) -> (Write, [u8; 11], [Write; 3]) {
    const MODE: u8 = 0x01;
    /// The second of the three small programs, in the registers that say what each one does.
    const LOADS: u8 = 0b01 << 2;
    const RUNS: u8 = 0b10 << 2;
    const PROGRAM: u8 = 0x30;
    const SET: u8 = 0x40;
    /// Waits in steps of 0.49 ms, or of 15.6 ms with the bit above them.
    const ON: u8 = 20;
    const OFF: u8 = 1 << 6 | 5;
    let strength = parts.into_iter().max().unwrap_or_default();
    // It sets the light, waits, turns it off, waits, and begins again.
    let program = [PROGRAM, SET, strength, ON, 0, SET, 0, OFF, 0, 0, 0];
    ([MODE, LOADS], program, [[MODE, RUNS], [MAP, blinking(parts)], [0x00, 0b1100_0000 | RUNS]])
}

/// What [`MAP`] is while these blink.
pub fn blinking([red, green, blue]: [u8; 3]) -> u8 {
    let goes = |part: u8, at: u8| if part == 0 { 0 } else { 0b10 << at };
    goes(red, 4) | goes(green, 2) | goes(blue, 0)
}

/// Every light by its register again, and no program.
pub const STEADY: [Write; 3] = [[MAP, 0], [0x01, 0], [0x00, 0b1100_0000]];

/// How bright the display is, from 0 to 255.
pub const fn display(level: u8) -> Write {
    [DISPLAY, level]
}

/// The next step of the display on its way to another brightness. From dark to full it takes ten.
pub fn towards(level: u8, end: u8) -> u8 {
    const STEP: u8 = 26;
    end.clamp(level.saturating_sub(STEP), level.saturating_add(STEP))
}
