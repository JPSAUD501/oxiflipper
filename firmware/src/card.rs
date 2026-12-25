// SPDX-License-Identifier: GPL-3.0-only

//! The slot of the SD card, on the wires that the display uses too. What is done with a card is in `crates/card`.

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
use oxiflipper_storage::{
    Fault, Stamp,
    sd::{self, Pace, Slot},
};
use oxiflipper_turns::Turn;

use crate::{
    interrupts::Interrupts,
    shared::{DisplayAndCard, Shared, Supply},
    turns::Turns,
};

pub type Keeper = oxiflipper_card::Keeper<CriticalSectionRawMutex, Socket, Device>;

pub fn keeper(contact: Peri<'static, PC10>, shared: &'static Shared) -> Keeper {
    Keeper::new(socket(contact, shared), Device)
}

pub fn socket(mut contact: Peri<'static, PC10>, shared: &'static Shared) -> Socket {
    listen(&mut contact);
    Socket { contact, supply: &shared.supply, bus: &shared.display_and_card }
}

#[embassy_executor::task]
pub async fn run(keeper: &'static Keeper) {
    keeper.run().await
}

pub struct Socket {
    contact: Peri<'static, PC10>,
    supply: &'static Turns<Supply>,
    bus: &'static Turns<DisplayAndCard>,
}

/// The contact closes to ground. The pin stays like this after the borrow ends, because nothing lets go of it.
fn listen(contact: &mut Peri<'static, PC10>) {
    core::mem::forget(Input::new(contact.reborrow(), Pull::Up));
}

fn has_card() -> bool {
    pac::GPIOC.idr().read().idr(10) == pac::gpio::vals::Idr::Low
}

async fn wait(micros: u32) -> Result<(), Fault> {
    Timer::after_micros(micros.into()).await;
    if has_card() { Ok(()) } else { Err(Fault::Gone) }
}

impl Slot for Socket {
    type Turn<'a> = OnBus<'a>;

    async fn turn(&mut self) -> OnBus<'_> {
        // The other tasks run in between, also with a card that never lets us wait. The one of the emulator is like that.
        yield_now().await;
        OnBus(self.bus.take().await)
    }

    async fn wake(&mut self) {
        let mut bus = self.bus.take().await;
        // It cannot fail without DMA and without anything to receive.
        _ = link(&mut bus, Pace::Slow).0.blocking_write(&[0xff_u8; 10]);
    }

    /// As upstream does it. The card has no power only when none comes through its wires either.
    async fn power_cycle(&mut self) {
        // Somebody uses the 3.3 V of the header, and would lose them too.
        let Some(mut supply) = self.supply.try_take() else {
            defmt::warn!("the card keeps its power, because the header needs it");
            return;
        };
        {
            let mut bus = self.bus.take().await;
            let bus = &mut *bus;
            let _wire = Output::new(bus.spi_in.reborrow(), Level::Low, Speed::Low);
            let _contact = Grounded::new(&mut self.contact);
            bus.card.set_low();
            supply.0.set_low();
            Timer::after_millis(250).await;
        }
        drop(supply);
        Timer::after_millis(100).await;
    }

    async fn wait(&mut self, micros: u32) -> Result<(), Fault> {
        wait(micros).await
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

pub struct OnBus<'a>(Turn<'a, CriticalSectionRawMutex, DisplayAndCard>);

impl sd::Turn for OnBus<'_> {
    type Line<'a>
        = Selected<'a>
    where
        Self: 'a;

    fn select(&mut self, pace: Pace) -> Selected<'_> {
        let (spi, select) = link(&mut self.0, pace);
        select.set_low();
        Selected { spi, select, pace }
    }
}

type Link<'a> = Spi<'a, Async, Master>;

/// The wires are at rest until the port has them, and the card is only selected after that.
fn link(bus: &mut DisplayAndCard, pace: Pace) -> (Link<'_>, &mut Output<'static>) {
    let mut config = Config::default();
    config.frequency = match pace {
        // 250 kHz, because the next step is over the 400 that a card can take.
        Pace::Slow => Hertz::khz(250),
        Pace::Fast => Hertz::mhz(16),
        Pace::High => Hertz::mhz(32),
    };
    let spi = Spi::new(
        bus.spi.reborrow(),
        bus.spi_clock.reborrow(),
        bus.spi_out.reborrow(),
        bus.spi_in.reborrow(),
        bus.out_dma.reborrow(),
        bus.in_dma.reborrow(),
        Interrupts,
        config,
    );
    (spi, &mut bus.card)
}

/// The card, from its select to the end of it. The port and the select are kept together, so the wires never float
/// while the card listens.
pub struct Selected<'a> {
    spi: Link<'a>,
    select: &'a mut Output<'static>,
    pace: Pace,
}

impl Selected<'_> {
    /// To set DMA up takes longer than a few bytes do, unless they are slow.
    fn is_short(&self, count: usize) -> bool {
        count <= 16 && self.pace != Pace::Slow
    }
}

impl Drop for Selected<'_> {
    fn drop(&mut self) {
        self.select.set_high();
        // The card lets go of its wire with these clocks. Nothing can be done about an error, and none can come.
        _ = self.spi.blocking_write(&[0xff_u8]);
    }
}

impl sd::Line for Selected<'_> {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        let sent =
            if self.is_short(bytes.len()) { self.spi.blocking_write(bytes) } else { self.spi.write(bytes).await };
        sent.map_err(failed)
    }

    async fn read(&mut self, into: &mut [u8]) -> Result<(), Fault> {
        // What comes takes the place of the ones that go.
        into.fill(0xff);
        let read = if self.is_short(into.len()) {
            self.spi.blocking_transfer_in_place(into)
        } else {
            self.spi.transfer_in_place(into).await
        };
        read.map_err(failed)
    }

    async fn wait(&mut self, micros: u32) -> Result<(), Fault> {
        wait(micros).await
    }
}

fn failed(error: Error) -> Fault {
    defmt::warn!("the card's bus: {}", error);
    Fault::Damaged
}

/// The rest of what the keeper needs to know.
pub struct Device;

impl Outside for Device {
    fn has_card(&self) -> bool {
        has_card()
    }

    fn now(&self) -> u32 {
        Instant::now().as_micros() as u32
    }

    /// Straight from the registers. Whoever sets the clock has it, and to read it changes nothing.
    fn date(&self) -> Stamp {
        if !pac::RTC.isr().read().inits() {
            return Stamp::EARLIEST;
        }
        // The date stands still from the first read to the second, so the two belong together.
        let (time, date) = (pac::RTC.tr().read(), pac::RTC.dr().read());
        Stamp {
            year: 2000 + u16::from(date.yt() * 10 + date.yu()),
            month: u8::from(date.mt()) * 10 + date.mu(),
            day: date.dt() * 10 + date.du(),
            hour: time.ht() * 10 + time.hu(),
            minute: time.mnt() * 10 + time.mnu(),
            second: time.st() * 10 + time.su(),
        }
    }

    async fn wait(&self, millis: u32) {
        Timer::after(Duration::from_millis(millis.into())).await;
    }
}
