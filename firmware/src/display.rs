// SPDX-License-Identifier: GPL-3.0-only

//! The 128x64 display, an ST7565 or ST7567 depending on when the Flipper was made.

use embassy_stm32::{
    gpio::{Level, Output},
    mode::Blocking,
    spi::{self, Spi, mode::Master},
};
use embassy_time::Timer;
use oxiflipper_design::Frame;
use oxiflipper_parts::identity::Panel;

mod command {
    pub const RESET: u8 = 0xe2;
    pub const BIAS_1_9: u8 = 0xa2;
    pub const COLUMNS_NORMAL: u8 = 0xa0;
    pub const ROWS_REVERSED: u8 = 0xc8;
    pub const FIRST_LINE_0: u8 = 0x40;
    /// The resistor ratio in the last three bits.
    pub const RESISTOR_RATIO: u8 = 0x20;
    /// The contrast is the next byte, from 0 to 63.
    pub const CONTRAST: u8 = 0x81;
    pub const POWER_ON: u8 = 0x2f;
    pub const SHOW_MEMORY: u8 = 0xa4;
    pub const DISPLAY_ON: u8 = 0xaf;
    /// The strip in the last four bits.
    pub const STRIP: u8 = 0xb0;
    pub const COLUMN_0: [u8; 2] = [0x10, 0x00];
}

/// What it is connected to.
pub struct Wires {
    pub spi: Spi<'static, Blocking, Master>,
    pub select: Output<'static>,
    /// High for pixels, low for commands.
    pub data: Output<'static>,
    /// The controller resets when this pin falls, so it is held for as long as the display is used.
    pub reset: Output<'static>,
}

pub struct Display {
    wires: Wires,
}

impl Display {
    pub async fn start(mut wires: Wires, panel: Panel) -> Result<Self, spi::Error> {
        wires.reset.set_low();
        Timer::after_millis(1).await;
        wires.reset.set_high();
        Timer::after_millis(1).await;

        let mut display = Self { wires };
        let (ratio, contrast) = panel.contrast();
        display.send(
            Level::Low,
            &[
                command::RESET,
                command::BIAS_1_9,
                command::COLUMNS_NORMAL,
                command::ROWS_REVERSED,
                command::FIRST_LINE_0,
                command::RESISTOR_RATIO | ratio,
                command::CONTRAST,
                contrast,
                command::POWER_ON,
            ],
        )?;
        display.show(&Frame::new())?;
        display.send(Level::Low, &[command::SHOW_MEMORY, command::DISPLAY_ON])?;
        Ok(display)
    }

    pub fn show(&mut self, frame: &Frame) -> Result<(), spi::Error> {
        for (strip, pixels) in (command::STRIP..).zip(frame.strips()) {
            self.send(Level::Low, &[strip, command::COLUMN_0[0], command::COLUMN_0[1]])?;
            self.send(Level::High, pixels)?;
        }
        Ok(())
    }

    fn send(&mut self, data: Level, bytes: &[u8]) -> Result<(), spi::Error> {
        self.wires.data.set_level(data);
        self.wires.select.set_low();
        let sent = self.wires.spi.blocking_write(bytes);
        self.wires.select.set_high();
        sent
    }
}
