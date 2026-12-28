// SPDX-License-Identifier: GPL-3.0-only

//! The data pin of the CC1101, of the one inside or of one on the header. The chip turns what it hears into this pin, or
//! this pin into what it sends, and the driver of the chip keeps it in that state for as long as this is there.
//!
//! TIM2 makes the times of both. The pin of the one inside belongs to it. The one of the header, B2, belongs to no timer:
//! it comes in through a comparator that looks at it, and goes out by DMA. Upstream has an interrupt for each edge there,
//! and half the resolution.

use core::{
    future::poll_fn,
    task::{Context, Poll, ready},
};

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Pull, Speed},
    pac,
    peripherals::{PA1, PB2, TIM2},
    timer::{Ch2, Dma as TimerDma, UpDma},
};
use oxiflipper_edges::{Entry, Levels, Plan, Tick, Waves, Width, low_and_high};
use oxiflipper_ports::{Heard, Late, codes::Debounce};
use oxiflipper_signal::{Level, Pulse, Source};

use super::{
    Clocked, Dma, Pin17, Stopped,
    comparator::{COMPARATOR_1, Comparator},
    mirror::{Mirror, PIN_17},
    player::{Connect, Feed, Player},
    recorder::{Filter, Input, Recorder, request},
    wave::{self, levels_of_b2, wave},
};

const TIMER_2: u8 = 1;

/// Which of the two.
pub enum Pin<'b> {
    Inside(Peri<'b, PA1>),
    /// With what looks at it, which is one that [`Comparator::on_header`] made.
    Header(Peri<'b, PB2>, &'b Comparator<'b>),
}

impl<'b> Pin<'b> {
    /// # Safety
    ///
    /// As for the one of [`Peri`].
    pub unsafe fn clone_unchecked(&self) -> Self {
        // SAFETY: the caller sees to it.
        unsafe {
            match self {
                Self::Inside(pin) => Self::Inside(pin.clone_unchecked()),
                Self::Header(pin, comparator) => Self::Header(pin.clone_unchecked(), comparator),
            }
        }
    }
}

/// What the chip hears, without the cuts that noise makes. A receiver and a recording both start from this.
pub struct Air<'b> {
    /// It goes before the timer.
    _mirror: Option<Mirror<'b>>,
    recorder: Recorder<'b>,
    debounce: Debounce,
    /// The last pulse before a silence went out, and the silence comes next.
    is_silent: bool,
}

impl<'b> Air<'b> {
    /// Nothing for `silence` microseconds is a silence.
    pub fn new(
        timer: Peri<'b, TIM2>,
        dma: Dma<'b>,
        pin: Pin<'b>,
        silence: u32,
        mirror: Option<Pin17<'b>>,
    ) -> Self {
        let (pin, channel, remap) = match pin {
            Pin::Inside(pin) => {
                let mut pin = Flex::new(pin);
                pin.set_as_af_unchecked(TIMER_2, AfType::input(Pull::None));
                (pin, 1, 0)
            }
            Pin::Header(pin, _) => {
                let mut pin = Flex::new(pin);
                pin.set_as_analog();
                (pin, 3, COMPARATOR_1)
            }
        };
        // The noise that is shorter than this would only keep the core busy.
        let input = Input { channel, high: Level::High, filter: Filter::Micros16, remap };
        // As the recorder has it: one channel takes the time when the input rises, and its neighbor when it falls.
        let edges = [channel, channel ^ 1].map(|channel| request(channel, &dma.first));
        let mirror = mirror.map(|parts| Mirror::new(parts, edges));
        let recorder = Recorder::new(timer, dma, pin, input, silence);
        Self { _mirror: mirror, recorder, debounce: Debounce::default(), is_silent: false }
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
pub struct Quiet<'b>(Driven<'b>);

impl<'b> Quiet<'b> {
    pub fn new(pin: Pin<'b>) -> Self {
        let (mut pin, way) = match pin {
            Pin::Inside(pin) => (Flex::new(pin), Way::Timer),
            Pin::Header(pin, _) => (Flex::new(pin), Way::Port),
        };
        pin.set_as_input(Pull::Down);
        Self(Driven { pin, way })
    }
}

/// Drives the pin while the chip is on the air. It is low, where the chip sends nothing, before a signal and after it.
pub struct Sender<'b> {
    /// These two go before the timer.
    mirror: Option<Mirror<'b>>,
    player: Player<'b, Shape, Driven<'b>>,
    timer: Clocked<'b, TIM2>,
}

impl<'b> Sender<'b> {
    /// Only once the chip is on the air, because until then it drives the pin too. `hear` gets each pulse once it went
    /// out.
    pub fn new(
        Quiet(mut driven): Quiet<'b>,
        timer: Peri<'b, TIM2>,
        dma: Dma<'b>,
        hear: Option<&'b dyn Fn(Pulse)>,
        mirror: Option<Pin17<'b>>,
    ) -> Self {
        driven.pin.set_low();
        driven.pin.set_as_output(Speed::Low);
        let timer = Clocked::new(timer);
        let request = UpDma::<TIM2>::request(&*dma.first);
        let (to, plan, pulses, mirror): (_, _, fn(Entry) -> [Pulse; 2], _) = match driven.way {
            Way::Timer => {
                let to = wave(wave::Output::Two, Tick::Microsecond);
                let mirror = mirror.map(|parts| {
                    // The level goes up where the timer compares, and down where it goes around.
                    let up = TimerDma::<TIM2, Ch2>::request(&*parts.high);
                    pac::TIM2.dier().modify(|w| w.set_ccde(1, true));
                    Mirror::new(parts, [up, request])
                });
                let waves = Waves::new(Tick::Microsecond, Width::ThirtyTwo, Level::Low);
                (to, Shape::Waves(waves), low_and_high, mirror)
            }
            Way::Port => {
                let (to, levels) = levels_of_b2(if mirror.is_some() { PIN_17 } else { 0 });
                (to, Shape::Levels(levels), level_of_port, mirror.map(Mirror::of_port))
            }
        };
        let player = Player::new(Feed { dma, request, to }, plan, driven).aloud(pulses, hear);
        Self { mirror, player, timer }
    }

    /// Lets go of the pin, also in the middle of a pulse. The chip leaves the air after this, and before the weak pull goes.
    pub fn stop(self) -> Quiet<'b> {
        let Self { mirror, player, timer } = self;
        let mut driven = player.stop();
        drop(mirror);
        drop(timer);
        driven.pin.set_as_input(Pull::Down);
        Quiet(driven)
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

/// The pin is an output, and low until the timer has it, or DMA writes to its port.
struct Driven<'b> {
    pin: Flex<'b>,
    way: Way,
}

#[derive(Clone, Copy)]
enum Way {
    Timer,
    Port,
}

impl Connect for Driven<'_> {
    fn connect(&mut self) {
        match self.way {
            Way::Timer => self.pin.set_as_af_unchecked(TIMER_2, AfType::output(OutputType::PushPull, Speed::Low)),
            // DMA drives the pin as it is.
            Way::Port => {}
        }
    }
}

/// The upper half of a word for a port has the pins that go down.
fn level_of_port(entry: Entry) -> [Pulse; 2] {
    let level = if entry.pin >> 16 == 0 { Level::High } else { Level::Low };
    [Pulse::new(level, entry.time.saturating_add(1)), Pulse::low(0)]
}

/// What the timer is told, by the way that a signal goes out.
enum Shape {
    Waves(Waves),
    Levels(Levels),
}

impl Shape {
    const fn plan(&self) -> &dyn Plan {
        match self {
            Self::Waves(waves) => waves,
            Self::Levels(levels) => levels,
        }
    }

    const fn plan_mut(&mut self) -> &mut dyn Plan {
        match self {
            Self::Waves(waves) => waves,
            Self::Levels(levels) => levels,
        }
    }
}

impl Plan for Shape {
    fn ahead(&self) -> u32 {
        self.plan().ahead()
    }

    fn step(&self) -> u32 {
        self.plan().step()
    }

    fn feed(&mut self, pulse: Pulse) {
        self.plan_mut().feed(pulse);
    }

    fn end(&mut self) {
        self.plan_mut().end();
    }

    fn next(&mut self) -> Option<Entry> {
        self.plan_mut().next()
    }

    fn rest(&self) -> Entry {
        self.plan().rest()
    }
}
