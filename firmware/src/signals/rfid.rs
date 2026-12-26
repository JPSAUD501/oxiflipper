// SPDX-License-Identifier: GPL-3.0-only

//! The antenna of RFID: a field that reads and writes cards, and a card in the field of somebody else.

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    Peri,
    gpio::{self, AfType, Flex, OutputType, Speed},
    pac,
    peripherals::{PA2, PA15, PB13, PB14, TIM1, TIM2},
    timer::UpDma,
};
use embassy_time::Timer;
use oxiflipper_edges::{Beat, Bursts, Tick, Waves, Width, field};
use oxiflipper_signal::{Carrier, Level, Source};

use super::{
    Clocked, Dma, Pull, Stopped,
    carrier::{self, carry},
    ground,
    player::{Feed, Registers, play},
    wave::{self, wave},
};
use crate::{
    bench::{LentPin, Silent},
    held::{Held, keep_still},
};

const TIMER_1: u8 = 1;
const TIMER_2: u8 = 1;
const TIMER_2_CLOCK: u8 = 2;

/// The two fields that cards answer to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Frequency {
    /// 125 kHz, on for half of each wave.
    Whole,
    /// 62.5 kHz, on for a fourth, for the cards that answer with the phase of half the frequency.
    Half,
}

impl Frequency {
    const fn carrier(self) -> Carrier {
        match self {
            Self::Whole => Carrier { frequency: 125_000, duty: 500_000 },
            Self::Half => Carrier { frequency: 62_500, duty: 250_000 },
        }
    }
}

/// What a field takes.
pub struct Antenna<'b> {
    pub timer: Peri<'b, TIM1>,
    pub out: &'b mut Silent<PB13>,
    pub pull: Peri<'b, PA2>,
    pub contact: Peri<'b, PB14>,
}

/// A field that is on until this is dropped. An [`Ear`](super::Ear) hears the cards in it.
pub struct Field<'b> {
    _out: LentPin<'b, PB13>,
    beat: Beat,
    to: Registers,
    _timer: Clocked<'b, TIM1>,
    /// Low while a card talks. A field that writes has to have the whole antenna.
    pull: Pull<'b>,
    _contact: Flex<'b>,
    _still: Held,
}

impl<'b> Field<'b> {
    /// None never happens, because both carriers are ones that the timer has.
    pub fn new(antenna: Antenna<'b>, frequency: Frequency) -> Option<Self> {
        let Antenna { timer, out, pull, contact } = antenna;
        let beat = Beat::new(frequency.carrier())?;
        let contact = ground(contact);
        let pull = Pull::off(pull);
        let timer = Clocked::new(timer);
        let to = carry(beat, carrier::Output::One, Level::High);
        let mut out = out.lend();
        let mut pin = Flex::new(out.pin());
        pin.set_as_af_unchecked(TIMER_1, AfType::output(OutputType::PushPull, Speed::Low));
        // It stays with the timer, and goes low with `out`.
        core::mem::forget(pin);
        to.timer.cr1().modify(|w| w.set_cen(true));
        Some(Self { _out: out, beat, to, _timer: timer, pull, _contact: contact, _still: keep_still() })
    }

    /// Turns the field off where a pulse is low, and has it on again after the last one. The lengths are whole waves, so
    /// what a card counts is what the pulses say.
    pub async fn write<S: Source>(&mut self, mut dma: Dma<'_>, source: &mut S) -> Result<(), Stopped<S::Error>> {
        let _alone = Alone::new(&mut self.pull);
        let request = UpDma::<TIM1>::request(&*dma.first);
        let feed = Feed { dma: dma.reborrow(), request, to: self.to };
        play(feed, Bursts::new(self.beat, Level::High), source, || {}).await
    }
}

/// Nothing pulls at the antenna while the field writes.
struct Alone<'a, 'b>(&'a mut Pull<'b>);

impl<'a, 'b> Alone<'a, 'b> {
    fn new(pull: &'a mut Pull<'b>) -> Self {
        pull.set(gpio::Level::High);
        Self(pull)
    }
}

impl Drop for Alone<'_, '_> {
    fn drop(&mut self) {
        self.0.set(gpio::Level::Low);
    }
}

/// What a card takes, or whoever wants to know if there is a field.
pub struct Coil<'b> {
    pub timer: Peri<'b, TIM2>,
    /// The waves of the reader's field.
    pub clock: Peri<'b, PA15>,
    pub pull: Peri<'b, PA2>,
    pub contact: Peri<'b, PB14>,
}

/// Loads the field of a reader while a pulse is high. The pulses keep step with that field, so without one this waits.
pub async fn be_card<S: Source>(coil: Coil<'_>, dma: Dma<'_>, source: &mut S) -> Result<(), Stopped<S::Error>> {
    let Coil { timer, clock, pull, contact } = coil;
    let _contact = ground(contact);
    let mut pull = Pull::off(pull);
    let _timer = Clocked::new(timer);
    let _clock = clock_in(clock);
    let request = UpDma::<TIM2>::request(&*dma.first);
    let feed = Feed { dma, request, to: wave(wave::Output::Three, Tick::FieldWave) };
    let connect = || {
        let mut pin = Flex::new(pull.0.reborrow());
        pin.set_as_af_unchecked(TIMER_2, AfType::output(OutputType::PushPull, Speed::Low));
        core::mem::forget(pin);
    };
    play(feed, Waves::new(Tick::FieldWave, Width::ThirtyTwo, Level::Low), source, connect).await
}

/// The frequency of the field around the device, if a reader makes one. It takes 20 ms.
pub async fn reader(coil: Coil<'_>) -> Option<u32> {
    let _still = keep_still();
    let Coil { timer, clock, pull, contact } = coil;
    let _contact = ground(contact);
    let _pull = Pull::off(pull);
    let _timer = Clocked::new(timer);
    let _clock = clock_in(clock);
    let to = wave(wave::Output::Three, Tick::FieldWave);
    to.time.write_value(u32::MAX);
    to.timer.cr1().modify(|w| w.set_cen(true));
    let look = || (pac::TIM2.cnt().read(), DWT::cycle_count());
    let (waves, beats) = look();
    Timer::after_millis(20).await;
    let (later_waves, later_beats) = look();
    let frequency = field::frequency(later_waves.wrapping_sub(waves), later_beats.wrapping_sub(beats));
    field::READER.contains(&frequency).then_some(frequency)
}

fn clock_in<'b>(pin: Peri<'b, PA15>) -> Flex<'b> {
    let mut pin = Flex::new(pin);
    pin.set_as_af_unchecked(TIMER_2_CLOCK, AfType::input(gpio::Pull::None));
    pin
}
