// SPDX-License-Identifier: GPL-3.0-only

//! The 128x64 display, an ST7565 or ST7567 depending on when the Flipper was made.

use embassy_stm32::{
    gpio::{Level, Output},
    mode::Blocking,
    spi::{Config, Error, Spi, mode::Master},
    time::Hertz,
};
use embassy_time::Timer;
use oxiflipper_design::Frame;
use oxiflipper_parts::identity::Panel;

use crate::{shared::DisplayAndCard, turns::Turns};

/// SPI2, while the display has it.
type Turn<'t> = crate::turns::Turn<'t, DisplayAndCard>;

const SPEED: Hertz = Hertz::mhz(4);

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

/// What it has for itself.
pub struct Wires {
    /// High for pixels, low for commands.
    pub data: Output<'static>,
    /// The controller resets when this pin falls, so it is held for as long as the display is used.
    pub reset: Output<'static>,
}

pub struct Display {
    wires: Wires,
}

impl Display {
    pub async fn start(mut wires: Wires, bus: &Turns<DisplayAndCard>, panel: Panel) -> Result<Self, Error> {
        wires.reset.set_low();
        Timer::after_millis(1).await;
        wires.reset.set_high();
        Timer::after_millis(1).await;

        let mut turn = bus.take().await;
        let mut link = Link::new(&mut wires.data, &mut turn);
        let (ratio, contrast) = panel.contrast();
        link.send(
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
        link.clear()?;
        link.send(Level::Low, &[command::SHOW_MEMORY, command::DISPLAY_ON])?;
        drop(link);
        Ok(Self { wires })
    }

    pub fn show(&mut self, mut turn: Turn<'_>, frame: &Frame) -> Result<(), Error> {
        Link::new(&mut self.wires.data, &mut turn).draw(frame)
    }
}

/// What it says while it has its turn.
struct Link<'t> {
    spi: Spi<'t, Blocking, Master>,
    select: &'t mut Output<'static>,
    data: &'t mut Output<'static>,
}

impl<'t> Link<'t> {
    fn new(data: &'t mut Output<'static>, bus: &'t mut DisplayAndCard) -> Self {
        let mut config = Config::default();
        config.frequency = SPEED;
        let spi =
            Spi::new_blocking_txonly(bus.spi.reborrow(), bus.spi_clock.reborrow(), bus.spi_out.reborrow(), config);
        Self { spi, select: &mut bus.display, data }
    }

    /// Apart from the task that it starts in, which would have a picture on the stack for as long as it runs.
    #[inline(never)]
    fn clear(&mut self) -> Result<(), Error> {
        self.draw(&Frame::new())
    }

    fn draw(&mut self, frame: &Frame) -> Result<(), Error> {
        for (strip, pixels) in (command::STRIP..).zip(frame.strips()) {
            self.send(Level::Low, &[strip, command::COLUMN_0[0], command::COLUMN_0[1]])?;
            self.send(Level::High, pixels)?;
        }
        Ok(())
    }

    fn send(&mut self, data: Level, bytes: &[u8]) -> Result<(), Error> {
        self.data.set_level(data);
        self.select.set_low();
        let sent = self.spi.blocking_write(bytes);
        self.select.set_high();
        sent
    }
}
