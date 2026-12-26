// SPDX-License-Identifier: GPL-3.0-only

//! The 128x64 display, an ST7565 or ST7567 depending on when the Flipper was made.

use embassy_stm32::{
    gpio::{Level, Output},
    mode::Blocking,
    spi::{Config, Error, Spi, mode::Master},
    time::Hertz,
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    mutex::{Mutex, MutexGuard},
    signal::Signal,
};
use embassy_time::Timer;
use oxiflipper_design::{Frame, HEIGHT, WIDTH};
use oxiflipper_parts::identity::{Panel, Voltages};

use crate::{shared::DisplayAndCard, turns::Turns};

/// SPI2, while the display has it.
type Turn<'t> = crate::turns::Turn<'t, DisplayAndCard>;

const SPEED: Hertz = Hertz::mhz(4);

mod command {
    pub const RESET: u8 = 0xe2;
    /// 1/9, or 1/7 with the last bit.
    pub const BIAS: u8 = 0xa2;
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
    panel: Panel,
    /// What it has.
    voltages: Voltages,
}

struct Wanted {
    /// What the person adds to the contrast of the panel.
    contrast: i8,
    /// In the place of all that, for a test of the panel.
    trial: Option<Voltages>,
}

static WANTED: CriticalSectionMutex<Wanted> = CriticalSectionMutex::new(Wanted { contrast: 0, trial: None });

/// The bytes that the display has.
pub type Picture = [u8; WIDTH * HEIGHT / 8];

/// What was drawn last, for a program that shows it too. Nobody waits while they have it.
static PICTURE: Mutex<CriticalSectionRawMutex, Picture> = Mutex::new([0; _]);
static DRAWN: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Waits for a picture after the last one that this told of.
#[allow(dead_code, reason = "only a program sees it")]
pub async fn drawn() {
    DRAWN.wait().await;
}

/// The last picture. Never wait for anything else while you have it.
#[allow(dead_code, reason = "only a program sees it")]
pub async fn picture() -> MutexGuard<'static, CriticalSectionRawMutex, Picture> {
    PICTURE.lock().await
}

/// More is darker. It counts from the next picture on, or from [`Display::adjust`].
pub fn set_contrast(contrast: i8) {
    WANTED.lock(|wanted| wanted.contrast = contrast);
}

/// The same for all of its voltages. None gives back what the person chose.
#[expect(dead_code, reason = "no test of the panel yet")]
pub fn try_voltages(trial: Option<Voltages>) {
    WANTED.lock(|wanted| wanted.trial = trial);
}

fn wanted(panel: Panel) -> Voltages {
    WANTED.lock(|wanted| wanted.trial.unwrap_or_else(|| panel.voltages(wanted.contrast)))
}

impl Display {
    pub async fn start(mut wires: Wires, bus: &Turns<DisplayAndCard>, panel: Panel) -> Result<Self, Error> {
        wires.reset.set_low();
        Timer::after_millis(1).await;
        wires.reset.set_high();
        Timer::after_millis(1).await;

        let mut turn = bus.take().await;
        let mut link = Link::new(&mut wires.data, &mut turn);
        let voltages = wanted(panel);
        link.send(
            Level::Low,
            &[command::RESET, command::COLUMNS_NORMAL, command::ROWS_REVERSED, command::FIRST_LINE_0],
        )?;
        link.adjust(voltages)?;
        link.send(Level::Low, &[command::POWER_ON])?;
        link.clear()?;
        link.send(Level::Low, &[command::SHOW_MEMORY, command::DISPLAY_ON])?;
        drop(link);
        Ok(Self { wires, panel, voltages })
    }

    pub fn show(&mut self, mut turn: Turn<'_>, frame: &Frame) -> Result<(), Error> {
        if let Ok(mut picture) = PICTURE.try_lock() {
            for (kept, strip) in picture.as_chunks_mut().0.iter_mut().zip(frame.strips()) {
                *kept = *strip;
            }
        }
        DRAWN.signal(());
        self.catch_up(&mut turn)?.draw(frame)
    }

    /// Whether it does not have the contrast that is wanted, and no new picture brings it.
    #[expect(dead_code, reason = "the interface asks once a program can change a setting")]
    pub fn is_behind(&self) -> bool {
        self.voltages != wanted(self.panel)
    }

    /// The contrast without a picture.
    #[expect(dead_code, reason = "the interface asks once a program can change a setting")]
    pub fn adjust(&mut self, mut turn: Turn<'_>) -> Result<(), Error> {
        self.catch_up(&mut turn).map(drop)
    }

    fn catch_up<'t>(&'t mut self, bus: &'t mut DisplayAndCard) -> Result<Link<'t>, Error> {
        let voltages = wanted(self.panel);
        let mut link = Link::new(&mut self.wires.data, bus);
        if voltages != self.voltages {
            link.adjust(voltages)?;
            self.voltages = voltages;
        }
        Ok(link)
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

    fn adjust(&mut self, Voltages { contrast, ratio, is_bias_seventh }: Voltages) -> Result<(), Error> {
        let bias = command::BIAS | u8::from(is_bias_seventh);
        let ratio = command::RESISTOR_RATIO | ratio & 0b111;
        self.send(Level::Low, &[bias, ratio, command::CONTRAST, contrast.min(Voltages::MOST)])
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
