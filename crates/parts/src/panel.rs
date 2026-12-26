// SPDX-License-Identifier: GPL-3.0-only

//! The 128x64 display, an ST7565 or ST7567 depending on when the Flipper was made. It takes commands while its data pin is
//! low, and pixels while it is high.

use crate::identity::Panel;

/// How fast its wires go.
pub const KILOHERTZ: u32 = 4000;

const RESET: u8 = 0xe2;
const BIAS_1_9: u8 = 0xa2;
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
const COLUMN_0: [u8; 2] = [0x10, 0x00];

/// After its reset. Its memory has anything in it, so [`ON`] comes after the first picture.
pub const fn start(panel: Panel) -> [u8; 9] {
    let (ratio, contrast) = panel.contrast();
    [RESET, BIAS_1_9, COLUMNS_NORMAL, ROWS_REVERSED, FIRST_LINE_0, RESISTOR_RATIO | ratio, CONTRAST, contrast, POWER_ON]
}

pub const ON: [u8; 2] = [SHOW_MEMORY, DISPLAY_ON];

/// Where the pixels that come next go: one of the eight strips, from the top.
pub const fn strip(strip: u8) -> [u8; 3] {
    [STRIP | strip, COLUMN_0[0], COLUMN_0[1]]
}
