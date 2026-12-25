// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that the driver of the Sub-GHz chip has, on a board that is only made up, so that the linker keeps
//! all of it. It is only measured, and never runs. When the firmware drives the chip, the firmware is what to measure,
//! and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/cc1101-size/Cargo.toml --target-dir target/cc1101-size \
//!     --target thumbv7em-none-eabihf
//! size -A target/cc1101-size/thumbv7em-none-eabihf/release/cc1101-size    # .text and .rodata
//! nm -S target/cc1101-size/thumbv7em-none-eabihf/release/cc1101-size | grep MEMORY
//! ```

#![no_std]
#![no_main]

use core::convert::Infallible;
use core::hint::black_box;
use core::panic::PanicInfo;
use core::pin::pin;
use core::task::{Context, Poll, Waker};

use embedded_hal::digital::{ErrorType as PinType, InputPin, OutputPin};
use embedded_hal::spi::{ErrorType as BusType, SpiBus};
use oxiflipper_cc1101::{
    Board, DataPin, Direct, Frequency, Front, LONGEST_PACKET, Packets, Payload, Place, Preset, Pull, Radio, Range,
    Rules, Trouble, Tuned, Wiring,
};

/// Each does as little as the compiler lets it, so that what is measured is the driver.
struct Pin;
struct Bus;
struct Clock;
struct Made;

impl Board for Made {
    type Bus = Bus;
    type Output = Pin;
    type Input = Pin;
    type Delay = Clock;
}

impl PinType for Pin {
    type Error = Infallible;
}

impl OutputPin for Pin {
    fn set_low(&mut self) -> Result<(), Infallible> {
        black_box(0);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        black_box(1);
        Ok(())
    }
}

impl InputPin for Pin {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(black_box(false))
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(black_box(true))
    }
}

impl DataPin for Pin {
    fn is_high(&mut self, pull: Pull) -> bool {
        black_box(pull) == Pull::Up
    }
}

impl BusType for Bus {
    type Error = Infallible;
}

impl SpiBus for Bus {
    fn read(&mut self, words: &mut [u8]) -> Result<(), Infallible> {
        black_box(words);
        Ok(())
    }

    fn write(&mut self, words: &[u8]) -> Result<(), Infallible> {
        black_box(words);
        Ok(())
    }

    fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), Infallible> {
        black_box((read, write));
        Ok(())
    }

    fn transfer_in_place(&mut self, words: &mut [u8]) -> Result<(), Infallible> {
        black_box(words);
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

impl embedded_hal::delay::DelayNs for Clock {
    fn delay_ns(&mut self, ns: u32) {
        black_box(ns);
    }

    fn delay_us(&mut self, us: u32) {
        black_box(us);
    }
}

impl embedded_hal_async::delay::DelayNs for Clock {
    async fn delay_ns(&mut self, ns: u32) {
        core::future::poll_fn(|_| if black_box(ns) == 0 { Poll::Ready(()) } else { Poll::Pending }).await;
    }

    async fn delay_us(&mut self, us: u32) {
        self.delay_ns(us).await;
    }
}

#[used]
static MEMORY_RADIO: [u8; size_of::<Radio<Made>>()] = [0; _];
#[used]
static MEMORY_TUNED: [u8; size_of::<Tuned<Made, Direct>>()] = [0; _];
#[used]
static MEMORY_PRESET: [u8; size_of::<Preset<Direct>>()] = [0; _];

fn rules() -> Rules<'static> {
    let range = if black_box(false) { Range::Extended } else { Range::Usual };
    Rules { range, place: if black_box(false) { Place::Ignored } else { Place::sold(black_box(1)) } }
}

async fn signal(mut tuned: Tuned<'_, Made, Direct>) -> Result<(), Trouble> {
    let mut receiving = tuned.receive().await?;
    black_box((receiving.strength()?, receiving.quality()?));
    receiving.confirm()?;
    drop(receiving);
    let mut tuned = tuned.retune(black_box(Frequency::new(868_350_000)).ok_or(Trouble::Absent)?).await?.isolate();
    let mut sending = tuned.send(&rules()).await?;
    sending.confirm()?;
    Ok(())
}

async fn packets(mut tuned: Tuned<'_, Made, Packets>) -> Result<(), Trouble> {
    let mut buffer = [0; LONGEST_PACKET];
    let mut receiving = tuned.receive().await?;
    let received = receiving.next(&mut buffer).await?;
    black_box(received);
    drop(receiving);
    tuned.send(&rules(), Payload::new(black_box(&buffer)).ok_or(Trouble::Absent)?).await
}

async fn everything(radio: &mut Radio<Made>, file: &[u8], hertz: u32) -> Result<(), Trouble> {
    radio.rest()?;
    black_box(radio.check(&mut Pin).await?);
    let frequency = Frequency::new(hertz).ok_or(Trouble::Absent)?;
    let custom = Preset::read(file).map_err(|problem| {
        black_box(problem);
        Trouble::Absent
    })?;
    let direct = [
        &Preset::AM270,
        &Preset::AM650,
        &Preset::FM238,
        &Preset::FM476,
        &Preset::SCAN_WIDE,
        &Preset::SCAN_NARROW,
        &custom,
    ];
    signal(radio.tune(direct[black_box(0)], frequency).await?).await?;
    let of_packets = [&Preset::GFSK, &Preset::MSK];
    packets(radio.tune(of_packets[black_box(0)], frequency).await?).await
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let wiring = Wiring { bus: Bus, select: Pin, ready: Pin, delay: Clock };
    let front = if black_box(true) { Front::Inside { switch: Pin } } else { Front::Header { amplifier: Some(Pin) } };
    let mut radio = Radio::new(wiring, front);
    let mut job = pin!(everything(&mut radio, black_box(&[]), black_box(433_920_000)));
    // The size of the job, for whoever reads the listing.
    black_box(size_of_val(&*job));
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(done) = job.as_mut().poll(&mut context) {
            black_box(done).ok();
            loop {}
        }
    }
}
