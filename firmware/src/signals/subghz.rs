// SPDX-License-Identifier: GPL-3.0-only

//! The data pin of the CC1101 inside. The chip turns what it hears into this pin, or this pin into what it sends, and the
//! driver of the chip keeps it in that state for as long as this is there.

use core::{
    future::poll_fn,
    task::{Context, Poll, ready},
};

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Pull, Speed},
    peripherals::{PA1, TIM2},
    timer::UpDma,
};
use oxiflipper_edges::{Tick, Waves, Width};
use oxiflipper_ports::{Heard, Late};
use oxiflipper_signal::{Level, Pulse, Source};
use oxiflipper_subghz::Debounce;

use super::{
    Clocked, Dma, Stopped,
    player::{Connect, Feed, Player},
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
    /// Nothing for `silence` microseconds is a silence.
    pub fn new(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA1>, silence: u32) -> Self {
        let mut pin = Flex::new(pin);
        pin.set_as_af_unchecked(TIMER_2, AfType::input(Pull::None));
        // The noise that is shorter than this would only keep the core busy.
        let input = Input { channel: 1, high: Level::High, filter: Filter::Micros16, remap: 0 };
        let recorder = Recorder::new(timer, dma, pin, input, silence);
        Self { recorder, debounce: Debounce::default(), is_silent: false }
    }

    /// What comes next. Dropped halfway, it loses nothing.
    pub async fn hear(&mut self, into: &mut [Pulse]) -> Heard {
        poll_fn(|cx| self.poll_hear(cx, into)).await
    }

    /// As [`Recorder::poll_hear`].
    pub fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        if core::mem::take(&mut self.is_silent) {
            return Poll::Ready(Heard::Silence);
        }
        loop {
            match ready!(self.recorder.poll_hear(cx, into)) {
                Heard::Pulses(0) => return Poll::Ready(Heard::Pulses(0)),
                Heard::Pulses(count) => {
                    // Each pulse gives one at most, so what is whole never gets ahead of what is not looked at yet.
                    let mut whole = 0;
                    for place in 0..count {
                        if let Some(pulse) = self.debounce.feed(into[place]) {
                            into[whole] = pulse;
                            whole += 1;
                        }
                    }
                    if whole > 0 {
                        return Poll::Ready(Heard::Pulses(whole));
                    }
                }
                Heard::Silence => {
                    let (Some(pulse), Some(place)) = (self.debounce.silence(), into.first_mut()) else {
                        return Poll::Ready(Heard::Silence);
                    };
                    *place = pulse;
                    self.is_silent = true;
                    return Poll::Ready(Heard::Pulses(1));
                }
                Heard::Lost => {
                    self.debounce = Debounce::default();
                    return Poll::Ready(Heard::Lost);
                }
            }
        }
    }
}

/// Our end of the pin while nobody drives it, with a weak pull that keeps it low. Between a chip that lets go and a timer
/// that is not there yet nobody has the pin, and with OOK a high one goes out. So this is there before the chip is told to
/// send, and until it has left the air.
pub struct Quiet<'b>(Flex<'b>);

impl<'b> Quiet<'b> {
    pub fn new(pin: Peri<'b, PA1>) -> Self {
        let mut pin = Flex::new(pin);
        pin.set_as_input(Pull::Down);
        Self(pin)
    }
}

/// Drives the pin while the chip is on the air. It is low, where the chip sends nothing, before a signal and after it.
pub struct Sender<'b> {
    /// It goes before the timer.
    player: Player<'b, Waves, Driven<'b>>,
    timer: Clocked<'b, TIM2>,
}

impl<'b> Sender<'b> {
    /// Only once the chip is on the air, because until then it drives the pin too.
    pub fn new(Quiet(mut pin): Quiet<'b>, timer: Peri<'b, TIM2>, dma: Dma<'b>) -> Self {
        pin.set_low();
        pin.set_as_output(Speed::Low);
        let timer = Clocked::new(timer);
        let request = UpDma::<TIM2>::request(&*dma.first);
        let feed = Feed { dma, request, to: wave(wave::Output::Two, Tick::Microsecond) };
        let plan = Waves::new(Tick::Microsecond, Width::ThirtyTwo, Level::Low);
        Self { player: Player::new(feed, plan, Driven(pin)), timer }
    }

    /// Lets go of the pin, also in the middle of a pulse. The chip leaves the air after this, and before the weak pull goes.
    pub fn stop(self) -> Quiet<'b> {
        let Self { player, timer } = self;
        let Driven(mut pin) = player.stop();
        drop(timer);
        pin.set_as_input(Pull::Down);
        Quiet(pin)
    }

    pub fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.player.poll_play(cx, pulses)
    }

    pub fn poll_left(&mut self, cx: &mut Context<'_>, micros: u32) -> Poll<Result<(), Late>> {
        self.player.poll_left(cx, micros)
    }

    /// Plays a whole signal, and there is one for each sender.
    pub async fn play<S: Source>(&mut self, source: &mut S) -> Result<(), Stopped<S::Error>> {
        self.player.play(source).await
    }
}

/// The pin is an output, and low until the timer has it.
struct Driven<'b>(Flex<'b>);

impl Connect for Driven<'_> {
    fn connect(&mut self) {
        self.0.set_as_af_unchecked(TIMER_2, AfType::output(OutputType::PushPull, Speed::Low));
    }
}
