// SPDX-License-Identifier: GPL-3.0-only

//! The 128x64 display, an ST7565 or ST7567 depending on when the Flipper was made. Whoever has a picture leaves it here
//! with [`change`], and what changed goes out by DMA in an interrupt of its own, above all other tasks. So a picture that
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
use oxiflipper_design::{Display as _, Frame, HEIGHT, WIDTH};
use oxiflipper_parts::{
    glass::Glass,
    identity::{Panel, Voltages},
    panel,
};

use crate::{
    interrupts::{self, Interrupts},
    shared::DisplayAndCard,
    turns::Turns,
};

const SPEED: Hertz = Hertz::khz(panel::KILOHERTZ);
/// To set DMA up takes longer than these many bytes do.
const SHORT: usize = 16;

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

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// Of a peripheral that nobody uses, as the one of the tasks.
#[interrupt]
fn SAI1() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

/// Turns it on, with what [`change`] left there by then. Once only.
pub fn start(wires: Wires, bus: &'static Turns<DisplayAndCard>, panel: Panel) {
    interrupt::SAI1.set_priority(interrupts::PICTURES);
    EXECUTOR.start(interrupt::SAI1).spawn(defmt::unwrap!(run(wires, bus, panel)));
}

/// This is the picture from now on.
#[allow(dead_code, reason = "only a program has a picture of its own")]
pub async fn show(frame: &Frame) {
    change(|glass| glass.take(frame)).await;
}

/// Changes what the person sees. While the picture before still goes out it waits for the end of that, and never for the
/// card. Only one may draw.
pub async fn change<T>(how: impl FnOnce(&mut Glass) -> T) -> T {
    let mut glass = GLASS.lock().await;
    let done = how(&mut glass);
    if glass.is_late() {
        PICTURES.store(PICTURES.load(Relaxed).wrapping_add(1), Relaxed);
        IS_LATE.store(true, Relaxed);
        NEW.signal(());
    }
    done
}

/// The bytes that the display has.
pub type Picture = [u8; WIDTH * HEIGHT / 8];

/// The last picture, without waiting. It gives nothing while that goes out: see [`is_free`].
#[allow(dead_code, reason = "only a program sees it")]
pub fn look(give: impl FnOnce(&Picture)) {
    if let Ok(glass) = GLASS.try_lock()
        && let Some(picture) = glass.picture().as_array()
    {
        give(picture);
    }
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
        link.command(&panel::start(has))?;
        GLASS.lock().await.forget();
        link.catch_up().await?;
        link.command(&panel::ON)?;
    }
    loop {
        NEW.wait().await;
        let mut turn = bus.take().await;
        let mut link = Link::new(&mut wires.data, &mut turn);
        let wanted = wanted(panel);
        if wanted != has {
            link.command(&panel::adjust(wanted))?;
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

    /// Sends all that is late.
    async fn catch_up(&mut self) -> Result<(), Error> {
        let mut glass = GLASS.lock().await;
        while let Some((strip, column, pixels)) = glass.next() {
            self.command(&panel::place(strip, column))?;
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
