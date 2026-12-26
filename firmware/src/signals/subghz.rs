// SPDX-License-Identifier: GPL-3.0-only

//! The data pin of the CC1101, of the one inside or of one on the header. The chip turns what it hears into this pin, or
//! this pin into what it sends, and the driver of the chip keeps it in that state for as long as this is there.
//!
//! TIM2 makes the times of both. The pin of the one inside belongs to it. The one of the header, B2, belongs to no timer:
//! it comes in through a comparator that looks at it, and goes out by DMA. Upstream has an interrupt for each edge there,
//! and half the resolution.

use core::ops::{Deref, DerefMut};

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Pull, Speed},
    peripherals::{COMP1, PA1, PB2, TIM2},
    timer::UpDma,
};
use oxiflipper_cc1101::{Board, Direct, Sending};
use oxiflipper_edges::{Heard, Tick, Waves, Width};
use oxiflipper_signal::{Level, Source};
use oxiflipper_subghz::{Debounce, SILENCE};

use super::{
    Clocked, Dma, Stopped,
    comparator::{COMPARATOR_1, On, Place},
    player::{Feed, play},
    recorder::{Filter, Input, Recorder},
    wave::{self, levels_of_b2, wave},
};

const TIMER_2: u8 = 1;

/// What the chip hears, without the cuts that noise makes. A receiver and a recording both start from this.
pub struct Air<'b> {
    recorder: Recorder<'b>,
    debounce: Debounce,
    /// The last pulse before a silence went out, and the silence comes next.
    is_silent: bool,
    _comparator: Option<On<'b>>,
}

impl<'b> Air<'b> {
    /// Of the chip inside.
    pub fn new(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA1>) -> Self {
        let mut pin = Flex::new(pin);
        pin.set_as_af_unchecked(TIMER_2, AfType::input(Pull::None));
        Self::over(timer, dma, pin, 1, None)
    }

    /// Of a module on the header.
    pub async fn on_header(
        timer: Peri<'b, TIM2>,
        dma: Dma<'b>,
        comparator: Peri<'b, COMP1>,
        pin: Peri<'b, PB2>,
    ) -> Self {
        let pin = Flex::new(pin);
        let comparator = On::new(comparator, Place::Header).await;
        Self::over(timer, dma, pin, 3, Some(comparator))
    }

    fn over(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Flex<'b>, channel: usize, comparator: Option<On<'b>>) -> Self {
        let remap = if comparator.is_some() { COMPARATOR_1 } else { 0 };
        // The noise that is shorter than this would only keep the core busy.
        let input = Input { channel, high: Level::High, filter: Filter::Micros16, remap };
        let recorder = Recorder::new(timer, dma, pin, input, SILENCE);
        Self { recorder, debounce: Debounce::default(), is_silent: false, _comparator: comparator }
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
    pin: Wire<'b>,
}

impl<'b> Standby<'b> {
    /// Before the chip inside is told to send.
    pub fn new(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA1>) -> Self {
        Self::over(timer, dma, Wire { pin: Flex::new(pin), is_on_header: false })
    }

    /// The same for a module on the header.
    pub fn on_header(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PB2>) -> Self {
        Self::over(timer, dma, Wire { pin: Flex::new(pin), is_on_header: true })
    }

    fn over(timer: Peri<'b, TIM2>, dma: Dma<'b>, mut pin: Wire<'b>) -> Self {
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
    pin: Wire<'b>,
}

impl<A> Sender<'_, A> {
    /// To ask the chip whether it still sends.
    pub const fn on_air(&mut self) -> &mut A {
        &mut self.on_air
    }

    pub async fn send<S: Source>(&mut self, source: &mut S) -> Result<(), Stopped<S::Error>> {
        let _timer = Clocked::new(self.timer.reborrow());
        let request = UpDma::<TIM2>::request(&*self.dma.first);
        if self.pin.is_on_header {
            let (to, levels) = levels_of_b2();
            // DMA drives the pin as it is.
            return play(Feed { dma: self.dma.reborrow(), request, to }, levels, source, || ()).await;
        }
        let mut pin = Switched(&mut self.pin);
        let feed = Feed { dma: self.dma.reborrow(), request, to: wave(wave::Output::Two, Tick::Microsecond) };
        play(feed, Waves::new(Tick::Microsecond, Width::ThirtyTwo, Level::Low), source, || pin.give_to_timer()).await
    }
}

impl<A> Drop for Sender<'_, A> {
    fn drop(&mut self) {
        self.pin.set_as_input(Pull::Down);
    }
}

/// It has no pull any more once this is dropped, because on the header anything may be on it.
struct Wire<'b> {
    pin: Flex<'b>,
    is_on_header: bool,
}

impl<'b> Deref for Wire<'b> {
    type Target = Flex<'b>;

    fn deref(&self) -> &Flex<'b> {
        &self.pin
    }
}

impl<'b> DerefMut for Wire<'b> {
    fn deref_mut(&mut self) -> &mut Flex<'b> {
        &mut self.pin
    }
}

impl Drop for Wire<'_> {
    fn drop(&mut self) {
        self.pin.set_as_input(Pull::None);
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
