// SPDX-License-Identifier: GPL-3.0-only

//! The 128x64 display, an ST7565 or ST7567 depending on when the Flipper was made. Whoever has a picture leaves it here
//! with [`show`], and what changed goes out by DMA in an interrupt of its own, above all other tasks. So a picture that
//! began to go out is whole within 2.2 ms, whatever the tasks are busy with, and the card has the bus back.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use embassy_executor::InterruptExecutor;
use embassy_stm32::{
    gpio::Output,
    interrupt,
    interrupt::InterruptExt,
    mode::Async,
    spi::{Config, Error, Spi, mode::Master},
    time::Hertz,
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    mutex::Mutex,
    signal::Signal,
};
use embassy_time::Timer;
use oxiflipper_design::Frame;
use oxiflipper_parts::{
    glass::Glass,
    identity::{Panel, Voltages},
};

use crate::{
    interrupts::{self, Interrupts},
    shared::DisplayAndCard,
    turns::Turns,
};

const SPEED: Hertz = Hertz::mhz(4);
/// To set DMA up takes longer than these many bytes do.
const SHORT: usize = 16;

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
    /// The first column, with its upper half in the last four bits of this one, and its lower half in those of the next.
    pub const COLUMN: [u8; 2] = [0x10, 0x00];
}

/// What it has for itself.
pub struct Wires {
    /// High for pixels, low for commands.
    pub data: Output<'static>,
    /// The controller resets when this pin falls, so it is held for as long as the display is used.
    pub reset: Output<'static>,
}

struct Wanted {
    /// What the person adds to the contrast of the panel.
    contrast: i8,
    /// In the place of all that, for a test of the panel.
    trial: Option<Voltages>,
}

static WANTED: CriticalSectionMutex<Wanted> = CriticalSectionMutex::new(Wanted { contrast: 0, trial: None });

/// How many pictures there were since the start.
static PICTURES: AtomicU32 = AtomicU32::new(0);
/// The newest picture. Only a picture that goes out keeps it for longer than it takes to write there.
static GLASS: Mutex<CriticalSectionRawMutex, Glass> = Mutex::new(Glass::new());
/// Some of it is not on the display yet.
static IS_LATE: AtomicBool = AtomicBool::new(false);
/// There is something to do for the display.
static NEW: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// All that was there is done.
static DONE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// There is a picture that a program does not have yet.
static DRAWN: Signal<CriticalSectionRawMutex, ()> = Signal::new();

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// Of a peripheral that nobody uses, as the one of the tasks.
#[interrupt]
fn SAI1() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

/// Turns it on, with what [`show`] was given by then. Once only.
pub fn start(wires: Wires, bus: &'static Turns<DisplayAndCard>, panel: Panel) {
    interrupt::SAI1.set_priority(interrupts::PICTURES);
    EXECUTOR.start(interrupt::SAI1).spawn(defmt::unwrap!(run(wires, bus, panel)));
}

/// This is the picture from now on. When the one before still goes out it waits for the end of that, and never for the
/// card. Only one may draw.
pub async fn show(frame: &Frame) {
    let mut glass = GLASS.lock().await;
    if glass.take(frame) {
        PICTURES.store(PICTURES.load(Relaxed).wrapping_add(1), Relaxed);
        IS_LATE.store(true, Relaxed);
        NEW.signal(());
        DRAWN.signal(());
    }
}

/// Waits for another picture after the last one that this told of. For one program that shows it too.
#[allow(dead_code, reason = "only a program sees it")]
pub async fn drawn() {
    DRAWN.wait().await;
}

/// Gives the bytes of the last picture. The next one waits meanwhile.
#[allow(dead_code, reason = "only a program sees it")]
pub async fn picture<T>(with: impl FnOnce(&[u8]) -> T) -> T {
    with(GLASS.lock().await.picture())
}

/// Waits until the last picture is on the display. Who draws the next one only then never draws one that nobody sees.
pub async fn is_free() {
    while IS_LATE.load(Relaxed) {
        DONE.wait().await;
    }
}

/// More is darker.
pub fn set_contrast(contrast: i8) {
    WANTED.lock(|wanted| wanted.contrast = contrast);
    NEW.signal(());
}

/// The same for all of its voltages. None gives back what the person chose.
#[cfg_attr(not(test), expect(dead_code, reason = "only a test of the panel does"))]
pub fn try_voltages(trial: Option<Voltages>) {
    WANTED.lock(|wanted| wanted.trial = trial);
    NEW.signal(());
}

#[expect(dead_code, reason = "no test is opened yet")]
pub fn pictures() -> u32 {
    PICTURES.load(Relaxed)
}

fn wanted(panel: Panel) -> Voltages {
    WANTED.lock(|wanted| wanted.trial.unwrap_or_else(|| panel.voltages(wanted.contrast)))
}

#[embassy_executor::task(name = "display")]
async fn run(mut wires: Wires, bus: &'static Turns<DisplayAndCard>, panel: Panel) {
    while let Err(error) = follow(&mut wires, bus, panel).await {
        defmt::error!("the display starts again: {}", error);
        Timer::after_millis(100).await;
    }
}

async fn follow(wires: &mut Wires, bus: &Turns<DisplayAndCard>, panel: Panel) -> Result<(), Error> {
    wires.reset.set_low();
    Timer::after_millis(1).await;
    wires.reset.set_high();
    Timer::after_millis(1).await;

    let mut has = wanted(panel);
    {
        let mut turn = bus.take().await;
        let mut link = Link::new(&mut wires.data, &mut turn);
        link.command(&[command::RESET, command::COLUMNS_NORMAL, command::ROWS_REVERSED, command::FIRST_LINE_0])?;
        link.adjust(has)?;
        link.command(&[command::POWER_ON])?;
        GLASS.lock().await.forget();
        link.catch_up().await?;
        link.command(&[command::SHOW_MEMORY, command::DISPLAY_ON])?;
    }
    loop {
        NEW.wait().await;
        let mut turn = bus.take().await;
        let mut link = Link::new(&mut wires.data, &mut turn);
        let wanted = wanted(panel);
        if wanted != has {
            link.adjust(wanted)?;
            has = wanted;
        }
        link.catch_up().await?;
    }
}

/// What it says while it has its turn.
struct Link<'t> {
    spi: Spi<'t, Async, Master>,
    select: &'t mut Output<'static>,
    data: &'t mut Output<'static>,
}

impl<'t> Link<'t> {
    fn new(data: &'t mut Output<'static>, bus: &'t mut DisplayAndCard) -> Self {
        let mut config = Config::default();
        config.frequency = SPEED;
        let spi = Spi::new_txonly(
            bus.spi.reborrow(),
            bus.spi_clock.reborrow(),
            bus.spi_out.reborrow(),
            bus.out_dma.reborrow(),
            Interrupts,
            config,
        );
        Self { spi, select: &mut bus.display, data }
    }

    fn adjust(&mut self, Voltages { contrast, ratio, is_bias_seventh }: Voltages) -> Result<(), Error> {
        let bias = command::BIAS | u8::from(is_bias_seventh);
        let ratio = command::RESISTOR_RATIO | ratio & 0b111;
        self.command(&[bias, ratio, command::CONTRAST, contrast.min(Voltages::MOST)])
    }

    /// Sends all that is late.
    async fn catch_up(&mut self) -> Result<(), Error> {
        let mut glass = GLASS.lock().await;
        while let Some((strip, column, pixels)) = glass.next() {
            let [upper, lower] = command::COLUMN;
            self.command(&[command::STRIP | strip, upper | column >> 4, lower | column & 0xf])?;
            self.pixels(pixels).await?;
            glass.has(strip);
        }
        IS_LATE.store(false, Relaxed);
        DONE.signal(());
        Ok(())
    }

    fn command(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.data.set_low();
        self.select.set_low();
        let sent = self.spi.blocking_write(bytes);
        self.select.set_high();
        sent
    }

    async fn pixels(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.data.set_high();
        self.select.set_low();
        let sent = if bytes.len() <= SHORT { self.spi.blocking_write(bytes) } else { self.spi.write(bytes).await };
        self.select.set_high();
        sent
    }
}
