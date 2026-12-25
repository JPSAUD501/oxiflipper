// SPDX-License-Identifier: GPL-3.0-only

//! The data pin of the CC1101. The chip turns what it hears into this pin, or this pin into what it sends, and the
//! driver of the chip keeps it in that state for as long as this is there.

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Pull, Speed},
    peripherals::{PA1, TIM2},
    timer::UpDma,
};
use oxiflipper_edges::{Tick, Waves, Width};
use oxiflipper_signal::{Level, Source};

use super::{
    Clocked, Dma, Stopped,
    player::{Feed, play},
    recorder::{Filter, Input, Recorder},
    wave::{self, wave},
};

const TIMER_2: u8 = 1;

/// Nobody there waits for a silence: without a signal the chip hears noise.
const NEVER: u32 = u32::MAX;

pub fn hear<'b>(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA1>) -> Recorder<'b> {
    let mut pin = Flex::new(pin);
    pin.set_as_af_unchecked(TIMER_2, AfType::input(Pull::None));
    // The noise that is shorter than this would only keep the core busy.
    let input = Input { channel: 1, high: Level::High, filter: Filter::Micros16, remap: 0 };
    Recorder::new(timer, dma, pin, input, NEVER)
}

/// Holds the pin low, where the chip sends nothing, before a signal and after it. So the chip can be told to send while
/// this is there, and has to be told to stop before it goes.
pub struct Sender<'b> {
    timer: Peri<'b, TIM2>,
    dma: Dma<'b>,
    pin: Flex<'b>,
}

impl<'b> Sender<'b> {
    pub fn new(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA1>) -> Self {
        let mut pin = Flex::new(pin);
        pin.set_low();
        pin.set_as_output(Speed::Low);
        Self { timer, dma, pin }
    }

    pub async fn send<S: Source>(&mut self, source: &mut S) -> Result<(), Stopped<S::Error>> {
        let _timer = Clocked::new(self.timer.reborrow());
        let mut pin = Switched(&mut self.pin);
        let request = UpDma::<TIM2>::request(&*self.dma.first);
        let feed = Feed { dma: self.dma.reborrow(), request, to: wave(wave::Output::Two, Tick::Microsecond) };
        play(feed, Waves::new(Tick::Microsecond, Width::ThirtyTwo, Level::Low), source, || pin.give_to_timer()).await
    }
}

struct Switched<'a, 'b>(&'a mut Flex<'b>);

impl Switched<'_, '_> {
    fn give_to_timer(&mut self) {
        self.0.set_as_af_unchecked(TIMER_2, AfType::output(OutputType::PushPull, Speed::Low));
    }
}

impl Drop for Switched<'_, '_> {
    fn drop(&mut self) {
        self.0.set_as_output(Speed::Low);
    }
}
