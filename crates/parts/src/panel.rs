// SPDX-License-Identifier: GPL-3.0-only

//! The 128x64 display, an ST7565 or ST7567 depending on when the Flipper was made. It takes commands while its data pin is
//! low, and pixels while it is high.

use crate::identity::Voltages;

/// How fast its wires go.
pub const KILOHERTZ: u32 = 4000;

const RESET: u8 = 0xe2;
/// 1/9, or 1/7 with the last bit.
const BIAS: u8 = 0xa2;
const COLUMNS_NORMAL: u8 = 0xa0;
const ROWS_REVERSED: u8 = 0xc8;
const FIRST_LINE_0: u8 = 0x40;
/// The resistor ratio in the last three bits.
const RESISTOR_RATIO: u8 = 0x20;
/// The contrast is the next byte, from 0 to 63.
const CONTRAST: u8 = 0x81;
const POWER_ON: u8 = 0x2f;
const SHOW_MEMORY: u8 = 0xa4;
const DISPLAY_ON: u8 = 0xaf;
/// The strip in the last four bits.
const STRIP: u8 = 0xb0;
/// The first column, with its upper half in the last four bits of this one, and its lower half in those of the next.
const COLUMN: [u8; 2] = [0x10, 0x00];

/// After its reset. Its memory has anything in it, so [`ON`] comes after the first picture.
pub const fn start(voltages: Voltages) -> [u8; 9] {
    let [bias, ratio, contrast, amount] = adjust(voltages);
    [RESET, COLUMNS_NORMAL, ROWS_REVERSED, FIRST_LINE_0, bias, ratio, contrast, amount, POWER_ON]
}

/// How dark its dots are. It can come at any time.
pub const fn adjust(Voltages { contrast, ratio, is_bias_seventh }: Voltages) -> [u8; 4] {
    let contrast = if contrast > Voltages::MOST { Voltages::MOST } else { contrast };
    [BIAS | is_bias_seventh as u8, RESISTOR_RATIO | ratio & 0b111, CONTRAST, contrast]
}

pub const ON: [u8; 2] = [SHOW_MEMORY, DISPLAY_ON];

/// Where the pixels that come next go: one of the eight strips, from the top.
pub const fn strip(strip: u8) -> [u8; 3] {
    place(strip, 0)
}

/// The same, from this column on.
pub const fn place(strip: u8, column: u8) -> [u8; 3] {
    [STRIP | strip, COLUMN[0] | column >> 4, COLUMN[1] | column & 0xf]
}
