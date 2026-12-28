// SPDX-License-Identifier: GPL-3.0-only

//! The speaker, for whoever has its turn: [`Tones`], a [`Stream`] of samples, or what a radio [`Hears`].

use core::{
    cell::RefCell,
    convert::Infallible,
    sync::atomic::{AtomicU16, Ordering::Relaxed},
};

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Speed},
    pac::{
        DMA1, DMAMUX1,
        bdma::{
            regs::Cr,
            vals::{Dir, Size},
        },
        timer::vals::{Ocm1ch, Urs},
    },
    peripherals::{DMA1_CH2, PB8, TIM16},
    timer::{UpDma, low_level::Timer},
};
use embassy_time::{Duration, Timer as Clock};
use oxiflipper_kit::Pitch;
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_speaker::{Pace, Pulses, Ring, Wave};

use crate::light;

/// The function of a pin on which this timer is its output: the one of the speaker, and A6 of the header, which
/// [`Loose::sound`](crate::header::Loose::sound) can have it on too. Read in ST's data for the chip.
pub const TIMER_16: u8 = 14;

/// The timer, on the pin of the speaker.
struct Output<'s> {
    timer: Timer<'s, TIM16>,
    pin: Flex<'s>,
}

impl<'s> Output<'s> {
    fn new(timer: Peri<'s, TIM16>, pin: Peri<'s, PB8>) -> Self {
        let mut output = Self { timer: Timer::new(timer), pin: Flex::new(pin) };
        output.stop();
        let timer = output.timer.regs_1ch_cmp();
        // What is written begins with the next wave, and DMA is only asked when the timer goes around by itself.
        timer.cr1().modify(|w| {
            w.set_arpe(true);
            w.set_urs(Urs::CounterOnly);
        });
        timer.ccmr_output(0).modify(|w| {
            w.set_ocm(0, Ocm1ch::PwmMode1);
            w.set_ocpe(0, true);
        });
        timer.ccer().modify(|w| w.set_cce(0, true));
        output.timer.set_moe(true);
        output
    }

    fn start(&mut self) {
        self.timer.start();
        self.pin.set_as_af_unchecked(TIMER_16, AfType::output(OutputType::PushPull, Speed::Low));
    }

    /// No current goes through the speaker while the pin is low.
    fn stop(&mut self) {
        self.pin.set_low();
        self.pin.set_as_output(Speed::Low);
        self.timer.stop();
        // Whoever has the output on another pin would keep the level where the wave stopped.
        self.timer.regs_1ch_cmp().ccr(0).write(|w| w.set_ccr(0));
        self.timer.regs_1ch_cmp().egr().write(|w| w.set_ug(true));
    }
}

/// Plays tones, with the parts of whoever has the speaker.
pub struct Tones<'s>(Output<'s>);

impl<'s> Tones<'s> {
    pub fn new(timer: Peri<'s, TIM16>, pin: Peri<'s, PB8>) -> Self {
        Self(Output::new(timer, pin))
    }

    /// Plays this one until the next. `push` says how long to push in each wave, from the longest that makes sense, which
    /// is half a wave and the loudest. 0 is silence.
    pub fn play(&mut self, pitch: Pitch, push: impl FnOnce(u16) -> u16) {
        let Some(Wave { prescaler, last }) = Wave::of(pitch) else { return self.0.stop() };
        let timer = self.0.timer.regs_1ch_cmp();
        // The wave that is there goes on to its end, and all three come with the next one. So a slide makes no clicks.
        timer.cr1().modify(|w| w.set_udis(true));
        timer.ccr(0).write(|w| w.set_ccr(push(last / 2)));
        timer.psc().write_value(prescaler);
        timer.arr().write(|w| w.set_arr(last));
        timer.cr1().modify(|w| w.set_udis(false));
        if !timer.cr1().read().cen() {
            timer.egr().write(|w| w.set_ug(true));
            self.0.start();
        }
    }
}

/// What a [`Stream`] takes from whoever has the speaker.
pub struct Parts<'s> {
    pub timer: Peri<'s, TIM16>,
    pub pin: Peri<'s, PB8>,
    pub dma: Peri<'s, DMA1_CH2>,
}

/// Plays samples, each one a pulse of the timer that DMA brings from a ring in memory.
///
/// What was played has to become silence before DMA comes around again. All that waits here does it, so whoever waits for
/// something else as well does it beside [`Stream::tend`].
pub struct Stream<'s> {
    output: Output<'s>,
    _dma: Peri<'s, DMA1_CH2>,
    /// How wide the pulse of each sample is.
    memory: &'s [AtomicU16],
    ring: Ring,
    pace: Pace,
    silence: i16,
}

/// The channel of DMA, counted from 0.
const CHANNEL: usize = 1;

impl<'s> Stream<'s> {
    /// `memory` is for four times [`SAMPLES`](oxiflipper_kit::SAMPLES), or less for who writes a few at a time. `silence`
    /// is the sample that is heard while there is no other.
    pub fn new(parts: Parts<'s>, pace: Pace, memory: &'s [AtomicU16], silence: i16) -> Self {
        let Parts { timer, pin, dma } = parts;
        let request = UpDma::<TIM16>::request(&*dma);
        let output = Output::new(timer, pin);
        let ring = Ring::new(memory.len() as u32);
        let mut stream = Self { output, _dma: dma, memory, ring, pace, silence };
        let silence = stream.width(silence);
        memory.iter().for_each(|place| place.store(silence, Relaxed));

        let timer = stream.output.timer.regs_1ch_cmp();
        timer.arr().write(|w| w.set_arr(pace.wave - 1));
        timer.rcr().write(|w| w.set_rep(pace.times - 1));
        timer.ccr(0).write(|w| w.set_ccr(silence));
        timer.egr().write(|w| w.set_ug(true));

        let channel = DMA1.ch(CHANNEL);
        DMAMUX1.ccr(CHANNEL).write(|w| w.set_dmareq_id(request));
        channel.par().write_value(timer.ccr(0).as_ptr() as u32);
        channel.mar().write_value(memory.as_ptr() as u32);
        channel.ndtr().write(|w| w.set_ndt(memory.len() as u32));
        channel.cr().write(|w| {
            w.set_dir(Dir::FromMemory);
            w.set_minc(true);
            w.set_circ(true);
            w.set_msize(Size::Bits16);
            w.set_psize(Size::Bits16);
            w.set_en(true);
        });
        timer.dier().modify(|w| w.set_ude(true));
        stream.output.start();
        stream
    }

    /// Plays these after all that wait already, as many as there is room for. How loud is what the person says by now.
    pub fn write(&mut self, samples: impl IntoIterator<Item = i16>) {
        self.follow();
        let half = light::comfort().push(self.pace.wave / 2);
        for sample in samples {
            let Some(place) = self.ring.claim() else { break };
            self.memory[place].store(Pace::width(sample, half), Relaxed);
        }
    }

    /// Comes back when there is room for this many, which is less than the memory by [`Ring::MARGIN`] twice.
    pub async fn room(&mut self, count: u32) {
        loop {
            self.follow();
            let lacks = count.saturating_sub(self.ring.room());
            if lacks == 0 {
                return;
            }
            self.rest(lacks).await;
        }
    }

    /// Goes on for as long as somebody waits for something else.
    pub async fn tend(&mut self) -> Infallible {
        loop {
            self.follow();
            self.rest(u32::MAX).await;
        }
    }

    /// Comes back when all of it was heard.
    pub async fn end(&mut self) {
        loop {
            self.follow();
            match self.ring.waiting() {
                0 => return,
                waiting => self.rest(waiting).await,
            }
        }
    }

    /// For so many samples, or until it is time to look after the ring.
    async fn rest(&self, samples: u32) {
        Clock::after(self.time(samples)).await;
    }

    fn time(&self, samples: u32) -> Duration {
        Duration::from_micros(self.pace.micros(samples.min(self.memory.len() as u32 / 4)))
    }

    fn follow(&mut self) {
        let to_go = DMA1.ch(CHANNEL).ndtr().read().ndt();
        let silence = self.width(self.silence);
        for place in self.ring.follow(to_go) {
            self.memory[place].store(silence, Relaxed);
        }
    }

    fn width(&self, sample: i16) -> u16 {
        Pace::width(sample, light::comfort().push(self.pace.wave / 2))
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        self.output.stop();
        self.output.timer.enable_update_dma(false);
        DMA1.ch(CHANNEL).cr().write_value(Cr(0));
    }
}

/// Plays what a radio hears, as it hears it. The ear has it as well as whoever runs [`Hears::tend`] beside the job.
#[expect(dead_code, reason = "no job listens yet")]
pub struct Hears<'s>(RefCell<Heard<'s>>);

struct Heard<'s> {
    stream: Stream<'s>,
    pulses: Pulses,
}

#[expect(dead_code, reason = "no job listens yet")]
impl<'s> Hears<'s> {
    /// More than there is in any signal that a person can tell from another.
    const RATE: u32 = 32_000;
    const PACE: Pace = match Pace::of(Self::RATE) {
        Some(pace) => pace,
        None => panic!("no stream has this rate"),
    };

    /// 512 places are 16 ms, and as late as anything is ever heard. While the radio is silent no current flows.
    pub fn new(parts: Parts<'s>, memory: &'s [AtomicU16]) -> Self {
        let stream = Stream::new(parts, Self::PACE, memory, i16::MIN);
        Self(RefCell::new(Heard { stream, pulses: Pulses::new(Self::RATE) }))
    }

    /// A pulse that is over. What there is no room for is left out, so the sound never falls behind the radio.
    pub fn hear(&self, pulse: Pulse) {
        let Heard { stream, pulses } = &mut *self.0.borrow_mut();
        stream.follow();
        // A silence that was longer than all that waited was heard already.
        if pulse.level() == Level::High || stream.ring.waiting() != 0 {
            stream.write(pulses.feed(pulse));
        }
    }

    /// Goes on for as long as somebody listens. Without it the last pulses come again and again.
    pub async fn tend(&self) -> Infallible {
        loop {
            let rest = {
                let Heard { stream, .. } = &mut *self.0.borrow_mut();
                stream.follow();
                stream.time(u32::MAX)
            };
            Clock::after(rest).await;
        }
    }
}
