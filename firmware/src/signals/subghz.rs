// SPDX-License-Identifier: GPL-3.0-only

//! The data pin of the CC1101. The chip turns what it hears into this pin, or this pin into what it sends, and the
//! driver of the chip keeps it in that state for as long as this is there.

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Pull, Speed},
    peripherals::{PA1, TIM2},
    timer::UpDma,
};
use oxiflipper_cc1101::{Board, Direct, Sending};
use oxiflipper_edges::{Heard, Tick, Waves, Width};
use oxiflipper_ports::codes::{Debounce, SILENCE};
use oxiflipper_signal::{Level, Source};

use super::{
    Clocked, Dma, Stopped,
    player::{Feed, play},
    recorder::{Filter, Input, Recorder},
    wave::{self, wave},
};

const TIMER_2: u8 = 1;

/// What the chip hears, without the cuts that noise makes. A receiver and a recording both start from this.
pub struct Air<'b> {
    recorder: Recorder<'b>,
    debounce: Debounce,
    /// The last pulse before a silence went out, and the silence comes next.
    is_silent: bool,
}

impl<'b> Air<'b> {
    pub fn new(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA1>) -> Self {
        let mut pin = Flex::new(pin);
        pin.set_as_af_unchecked(TIMER_2, AfType::input(Pull::None));
        // The noise that is shorter than this would only keep the core busy.
        let input = Input { channel: 1, high: Level::High, filter: Filter::Micros16, remap: 0 };
        let recorder = Recorder::new(timer, dma, pin, input, SILENCE);
        Self { recorder, debounce: Debounce::default(), is_silent: false }
    }

    /// What comes next. Dropped halfway, it loses nothing.
    pub async fn hear(&mut self) -> Heard {
        loop {
            if core::mem::take(&mut self.is_silent) {
                return Heard::Silence;
            }
            let whole = match self.recorder.hear().await {
                Heard::Pulse(pulse) => self.debounce.feed(pulse),
                Heard::Silence => {
                    self.is_silent = true;
                    self.debounce.silence()
                }
                Heard::Lost => {
                    self.debounce = Debounce::default();
                    return Heard::Lost;
                }
            };
            if let Some(pulse) = whole {
                return Heard::Pulse(pulse);
            }
        }
    }
}

/// The chip sends what the data pin says for as long as this is there. Before and after, it drives the pin itself.
pub trait OnAir {}

impl<B: Board> OnAir for Sending<'_, B, Direct> {}

/// The pin for a signal while the chip is not on the air yet. Nothing here drives it, and a weak pull keeps it low in
/// the moment in which the chip has let go and nobody has it: with OOK, a high pin goes out.
pub struct Standby<'b> {
    timer: Peri<'b, TIM2>,
    dma: Dma<'b>,
    pin: Flex<'b>,
}

impl<'b> Standby<'b> {
    /// Before the chip is told to send.
    pub fn new(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA1>) -> Self {
        let mut pin = Flex::new(pin);
        pin.set_as_input(Pull::Down);
        Self { timer, dma, pin }
    }

    pub fn start<A: OnAir>(self, on_air: A) -> Sender<'b, A> {
        let Self { timer, dma, mut pin } = self;
        pin.set_low();
        pin.set_as_output(Speed::Low);
        Sender { on_air, timer, dma, pin }
    }
}

/// Holds the pin low, where the chip sends nothing, before a signal and after it. It gives the pin back before the chip
/// leaves the air.
pub struct Sender<'b, A> {
    /// It goes after the pin was given back, and before the weak pull does.
    on_air: A,
    timer: Peri<'b, TIM2>,
    dma: Dma<'b>,
    pin: Flex<'b>,
}

impl<A> Sender<'_, A> {
    /// To ask the chip whether it still sends.
    pub const fn on_air(&mut self) -> &mut A {
        &mut self.on_air
    }

    pub async fn send<S: Source>(&mut self, source: &mut S) -> Result<(), Stopped<S::Error>> {
        let _timer = Clocked::new(self.timer.reborrow());
        let mut pin = Switched(&mut self.pin);
        let request = UpDma::<TIM2>::request(&*self.dma.first);
        let feed = Feed { dma: self.dma.reborrow(), request, to: wave(wave::Output::Two, Tick::Microsecond) };
        play(feed, Waves::new(Tick::Microsecond, Width::ThirtyTwo, Level::Low), source, || pin.give_to_timer()).await
    }
}

impl<A> Drop for Sender<'_, A> {
    fn drop(&mut self) {
        self.pin.set_as_input(Pull::Down);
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
