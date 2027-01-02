// SPDX-License-Identifier: GPL-3.0-only

//! The slot of the SD card, on the wires that the display uses too. What is done with a card is in `crates/card`.

use core::sync::atomic::Ordering::Relaxed;

/// Inside of this, so that a trial which takes the card needs nothing else.
#[path = "fiber.rs"]
mod fiber;

use embassy_futures::yield_now;
use embassy_stm32::{
    Peri,
    gpio::{Flex, Input, Level, Output, OutputOpenDrain, Pull, Speed},
    mode::Async,
    pac,
    peripherals::PC10,
    spi::{Config, Error, Spi, mode::Master},
    time::Hertz,
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_card::Outside;
use oxiflipper_ports::Disk;
use oxiflipper_storage::{
    Fault, Stamp, Volume,
    sd::{Card, Cause, Pace, Slot},
};

use crate::{
    calendar,
    interrupts::Interrupts,
    log,
    shared::{DisplayAndCard, Shared, Supply},
    turns::{Turn, Turns},
};

pub type Keeper = oxiflipper_card::Keeper<CriticalSectionRawMutex, Socket, Device>;

/// The files of the card, for plain code that has it until it is done.
#[allow(dead_code, reason = "a trial may have nobody who needs it")]
pub type OfCard = Volume<Disk<'static, Card<Socket>>>;

pub fn keeper(contact: Peri<'static, PC10>, shared: &'static Shared) -> Keeper {
    Keeper::new(socket(contact, shared), Device(shared))
}

pub fn socket(mut contact: Peri<'static, PC10>, shared: &'static Shared) -> Socket {
    listen(&mut contact);
    Socket { contact, supply: &shared.supply, bus: &shared.display_and_card, selected: None }
}

#[embassy_executor::task(name = "card", embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(keeper: &'static Keeper) {
    keeper.run().await
}

pub struct Socket {
    contact: Peri<'static, PC10>,
    supply: &'static Turns<Supply>,
    bus: &'static Turns<DisplayAndCard>,
    selected: Option<Selected>,
}

/// What the card has while it is selected. The port goes before the turn with its parts.
struct Selected {
    spi: Link,
    pace: Pace,
    turn: Turn<'static, DisplayAndCard>,
}

type Link = Spi<'static, Async, Master>;

/// The contact closes to ground. The pin stays like this after the borrow ends, because nothing lets go of it.
fn listen(contact: &mut Peri<'static, PC10>) {
    core::mem::forget(Input::new(contact.reborrow(), Pull::Up));
}

fn has_card() -> bool {
    pac::GPIOC.idr().read().idr(10) == pac::gpio::vals::Idr::Low
}

impl Slot for Socket {
    fn run(work: &mut dyn FnMut()) -> impl Future<Output = ()> {
        fiber::run(work)
    }

    fn select(&mut self, pace: Pace) -> Result<(), Fault> {
        // The other tasks run in between, also with a card that never lets us wait. The one of the emulator is like that.
        fiber::wait(yield_now())?;
        let mut turn = fiber::wait(self.bus.take())?;
        let spi = link(&mut turn, pace);
        turn.card.set_low();
        self.selected = Some(Selected { spi, pace, turn });
        Ok(())
    }

    fn let_go(&mut self) {
        if let Some(Selected { mut spi, mut turn, .. }) = self.selected.take() {
            turn.card.set_high();
            // The card lets go of its wire with these clocks.
            if let Err(error) = spi.blocking_write(&[0xff_u8]) {
                failed(error);
            }
            drop(spi);
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        let Some(Selected { spi, pace, .. }) = &mut self.selected else { return Err(Fault::Gone) };
        let sent = if is_short(bytes, *pace) { spi.blocking_write(bytes) } else { fiber::wait(spi.write(bytes))? };
        sent.map_err(failed)
    }

    fn read(&mut self, into: &mut [u8]) -> Result<(), Fault> {
        let Some(Selected { spi, pace, .. }) = &mut self.selected else { return Err(Fault::Gone) };
        // What comes takes the place of the ones that go.
        into.fill(0xff);
        let read = if is_short(into, *pace) {
            spi.blocking_transfer_in_place(into)
        } else {
            fiber::wait(spi.transfer_in_place(into))?
        };
        read.map_err(failed)
    }

    fn wake(&mut self) -> Result<(), Fault> {
        let mut bus = fiber::wait(self.bus.take())?;
        // It cannot fail without DMA and without anything to receive.
        _ = link(&mut bus, Pace::Slow).blocking_write(&[0xff_u8; 10]);
        Ok(())
    }

    /// As upstream does it. The card has no power only when none comes through its wires either.
    fn power_cycle(&mut self) -> Result<(), Fault> {
        // Somebody uses the 3.3 V of the header, and would lose them too.
        let Some(mut supply) = self.supply.try_take() else {
            defmt::warn!("the card keeps its power, because the header needs it");
            return Ok(());
        };
        {
            let mut bus = fiber::wait(self.bus.take())?;
            let bus = &mut *bus;
            let _wire = Output::new(bus.spi_in.reborrow(), Level::Low, Speed::Low);
            let _contact = Grounded::new(&mut self.contact);
            bus.card.set_low();
            supply.0.set_low();
            fiber::wait(Timer::after_millis(250))?;
        }
        drop(supply);
        fiber::wait(Timer::after_millis(100))
    }

    fn wait(&mut self, micros: u32) -> Result<(), Fault> {
        fiber::wait(Timer::after_micros(micros.into()))?;
        if has_card() { Ok(()) } else { Err(Fault::Gone) }
    }

    fn went_wrong(&mut self, cause: &Cause) {
        log::say!(oxiflipper_services::log::Level::Warning, "card", "{cause}");
    }
}

/// The contact, while it is a wire like the others. It is never driven high, because the card holds it to ground.
struct Grounded<'a>(&'a mut Peri<'static, PC10>);

impl<'a> Grounded<'a> {
    fn new(contact: &'a mut Peri<'static, PC10>) -> Self {
        core::mem::forget(OutputOpenDrain::new(contact.reborrow(), Level::Low, Speed::Low));
        Self(contact)
    }
}

impl Drop for Grounded<'_> {
    fn drop(&mut self) {
        // It lets go of the pin, which would drive for an instant if it became an input right away.
        drop(Flex::new(self.0.reborrow()));
        listen(self.0);
    }
}

/// To set DMA up takes longer than a few bytes do, unless they are slow.
fn is_short(bytes: &[u8], pace: Pace) -> bool {
    bytes.len() <= 16 && pace != Pace::Slow
}

/// The port with its wires, which are at rest until it has them, so they never float while the card listens. It has to go
/// before the turn does.
fn link(bus: &mut DisplayAndCard, pace: Pace) -> Link {
    let mut config = Config::default();
    config.frequency = match pace {
        // 250 kHz, because the next step is over the 400 that a card can take.
        Pace::Slow => Hertz::khz(250),
        Pace::Fast => Hertz::mhz(16),
        Pace::High => Hertz::mhz(32),
    };
    // SAFETY: only whoever has the turn uses these parts, and both callers drop the port before their turn.
    let (spi, clock, out, into, out_dma, in_dma) = unsafe {
        (
            bus.spi.clone_unchecked(),
            bus.spi_clock.clone_unchecked(),
            bus.spi_out.clone_unchecked(),
            bus.spi_in.clone_unchecked(),
            bus.out_dma.clone_unchecked(),
            bus.in_dma.clone_unchecked(),
        )
    };
    Spi::new(spi, clock, out, into, out_dma, in_dma, Interrupts, config)
}

fn failed(error: Error) -> Fault {
    defmt::warn!("the card's bus: {}", error);
    Fault::Damaged
}

/// The rest of what the keeper needs to know.
pub struct Device(&'static Shared);

impl Outside for Device {
    fn has_card(&self) -> bool {
        has_card()
    }

    fn now(&self) -> u32 {
        Instant::now().as_micros() as u32
    }

    fn date(&self) -> Stamp {
        let now = calendar::now();
        Stamp { year: now.year, month: now.month, day: now.day, hour: now.hour, minute: now.minute, second: now.second }
    }

    async fn wait(&self, millis: u32) {
        Timer::after(Duration::from_millis(millis.into())).await;
    }

    fn has_open_app(&self) -> bool {
        self.0.has_open_app.load(Relaxed)
    }
}
