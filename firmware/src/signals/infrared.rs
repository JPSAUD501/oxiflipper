// SPDX-License-Identifier: GPL-3.0-only

//! Infrared: what the receiver hears, and what a light sends.

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, Input as Contact, OutputType, Pull, Speed},
    peripherals::{PA0, PA7, PB9, TIM1, TIM2},
    timer::UpDma,
};
use embassy_time::Timer;
use oxiflipper_edges::{Beat, Bursts};
use oxiflipper_signal::{Carrier, Level, Source};

use super::{
    Clocked, Dma, Stopped,
    carrier::{Output, carry},
    player::{Feed, play},
    recorder::{Filter, Input, Recorder},
};
use crate::bench::Silent;

/// TIM1 and TIM2, on all of these pins.
const TIMER: u8 = 1;

/// The longest space inside of a signal, in microseconds.
const SILENCE: u32 = 150_000;

pub fn hear<'b>(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA0>) -> Recorder<'b> {
    let mut pin = Flex::new(pin);
    pin.set_as_af_unchecked(TIMER, AfType::input(Pull::None));
    // The receiver pulls the pin down while it sees light.
    let input = Input { channel: 0, high: Level::Low, filter: Filter::None, remap: 0 };
    Recorder::new(timer, dma, pin, input, SILENCE)
}

/// What sends.
pub enum Light<'b> {
    /// The LEDs of the device.
    Inside(&'b mut Silent<PB9>),
    /// A module on the header, with its signal on pin 2. It needs the 5 V, which somebody else turns on.
    Module(Peri<'b, PA7>),
}

/// Whether there is a module. It pulls its pin down, and nothing else on the header does.
pub async fn has_module(pin: Peri<'_, PA7>) -> bool {
    let contact = Contact::new(pin, Pull::Up);
    // Upstream gives it 1 ms, and `after_millis(1)` can be a little less.
    Timer::after_millis(2).await;
    contact.is_low()
}

/// Why nothing was sent, or not all.
#[derive(Debug, defmt::Format)]
pub enum Fault<E> {
    /// There is no such carrier here: from 10 kHz to 1 MHz, and on for some part of each wave.
    Carrier,
    Stopped(Stopped<E>),
}

/// Sends a signal to its end. The light is off when it comes back, and also when it is dropped.
pub async fn send<S: Source>(
    timer: Peri<'_, TIM1>,
    dma: Dma<'_>,
    light: Light<'_>,
    carrier: Carrier,
    source: &mut S,
) -> Result<(), Fault<S::Error>> {
    let beat = Beat::new(carrier).ok_or(Fault::Carrier)?;
    let mut inside;
    let (mut pin, output) = match light {
        Light::Inside(silent) => {
            inside = silent.lend();
            (Flex::new(inside.pin()), Output::Three)
        }
        Light::Module(pin) => (Flex::new(pin), Output::One),
    };
    pin.set_low();
    pin.set_as_output(Speed::High);

    let _timer = Clocked::new(timer);
    let request = UpDma::<TIM1>::request(&*dma.first);
    let feed = Feed { dma, request, to: carry(beat, output, Level::Low) };
    let connect = || pin.set_as_af_unchecked(TIMER, AfType::output(OutputType::PushPull, Speed::High));
    play(feed, Bursts::new(beat, Level::Low), source, connect).await.map_err(Fault::Stopped)
}
