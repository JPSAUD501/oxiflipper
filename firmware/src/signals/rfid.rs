// SPDX-License-Identifier: GPL-3.0-only

//! The antenna of RFID: a field that reads and writes cards, and a card in the field of somebody else.

use core::task::{Context, Poll};

use embassy_stm32::{
    Peri,
    gpio::{self, AfType, Flex, OutputType, Speed},
    pac,
    peripherals::{PA2, PA15, PB13, PB14, TIM1, TIM2},
    timer::UpDma,
};
use oxiflipper_edges::{Beat, Bursts, Tick, Waves, Width};
use oxiflipper_ports::Late;
use oxiflipper_signal::{Carrier, Level, Pulse};

use super::{
    Clocked, Dma, Pull,
    carrier::{self, carry},
    ground,
    player::{Connect, Feed, Player, Registers},
    wave::{self, wave},
};
use crate::{
    bench::{LentPin, Silent},
    held::{Held, keep_still},
};

const TIMER_1: u8 = 1;
const TIMER_2: u8 = 1;
const TIMER_2_CLOCK: u8 = 2;

/// A field that is on until this is dropped. An [`Ear`](super::Ear) hears the cards in it, and [`Gaps`] write them.
pub struct Field<'b> {
    _out: LentPin<'b, PB13>,
    beat: Beat,
    /// What the pin does while nothing is said.
    at_rest: Level,
    to: Registers,
    _timer: Clocked<'b, TIM1>,
    /// Low while a card talks. A field that writes has to have the whole antenna.
    pull: Pull<'b>,
    _contact: Flex<'b>,
    _still: Held,
}

impl<'b> Field<'b> {
    /// There is none for a carrier that is not from 10 kHz to 1 MHz, and none for one that is never off, or never on. That
    /// would be a current through the coil that does not end.
    pub fn new(
        timer: Peri<'b, TIM1>,
        out: &'b mut Silent<PB13>,
        pull: Peri<'b, PA2>,
        contact: Peri<'b, PB14>,
        carrier: Carrier,
    ) -> Option<Self> {
        Self::of(timer, out, pull, contact, Beat::new(carrier)?)
    }

    /// The same, in beats of the timer.
    pub fn of(
        timer: Peri<'b, TIM1>,
        out: &'b mut Silent<PB13>,
        pull: Peri<'b, PA2>,
        contact: Peri<'b, PB14>,
        beat: Beat,
    ) -> Option<Self> {
        if beat.off == 0 || beat.off >= beat.period {
            return None;
        }
        Some(Self::with(timer, out, pull, contact, beat, Level::High))
    }

    /// No field: the coil is off, and only what [`gaps`](Self::gaps) takes turns it on, for a whole high pulse without a
    /// wave. Whoever gives the pulses sees to it that the current ends.
    pub fn bare(
        timer: Peri<'b, TIM1>,
        out: &'b mut Silent<PB13>,
        pull: Peri<'b, PA2>,
        contact: Peri<'b, PB14>,
    ) -> Option<Self> {
        /// Its waves are the step of the lengths, 4 us, and all of each is on.
        const STEADY: Carrier = Carrier { frequency: 250_000, duty: 1_000_000 };
        Some(Self::with(timer, out, pull, contact, Beat::new(STEADY)?, Level::Low))
    }

    fn with(
        timer: Peri<'b, TIM1>,
        out: &'b mut Silent<PB13>,
        pull: Peri<'b, PA2>,
        contact: Peri<'b, PB14>,
        beat: Beat,
        at_rest: Level,
    ) -> Self {
        let contact = ground(contact);
        let pull = Pull::off(pull);
        let timer = Clocked::new(timer);
        let to = carry(beat, carrier::Output::One, at_rest);
        let mut out = out.lend();
        let mut pin = Flex::new(out.pin());
        pin.set_as_af_unchecked(TIMER_1, AfType::output(OutputType::PushPull, Speed::Low));
        // It stays with the timer, and goes low with `out`.
        core::mem::forget(pin);
        to.timer.cr1().modify(|w| w.set_cen(true));
        Self { _out: out, beat, at_rest, to, _timer: timer, pull, _contact: contact, _still: keep_still() }
    }

    /// Whether it is to write, or a card is to be heard in it.
    pub fn set_writing(&mut self, is_writing: bool) {
        self.pull.set(if is_writing { gpio::Level::High } else { gpio::Level::Low });
    }

    /// What writes a card. It has to go before the field does.
    pub fn gaps(&mut self, dma: Dma<'b>) -> Gaps<'b> {
        self.set_writing(true);
        let request = UpDma::<TIM1>::request(&*dma.first);
        Gaps(Player::new(Feed { dma, request, to: self.to }, Bursts::new(self.beat, self.at_rest), || {}))
    }
}

/// Turns the field off where a pulse is low, and has it as it was at first after the last one, and as soon as this is
/// dropped. The lengths are whole waves, so what a card counts is what the pulses say.
pub struct Gaps<'b>(Player<'b, Bursts, fn()>);

impl Gaps<'_> {
    /// Takes the pulses that come next, but never more than 50 ms ahead.
    pub fn poll_write(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.0.poll_feed(cx, pulses)
    }

    /// Ready when the last one is over.
    pub fn poll_over(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Late>> {
        self.0.poll_left(cx, 0)
    }
}

/// Loads the field of a reader while a pulse is high. The pulses keep step with that field, so without one they wait.
pub struct Card<'b> {
    /// It goes before the timer, and lets go of the antenna.
    player: Player<'b, Waves, Load<'b>>,
    _timer: Clocked<'b, TIM2>,
    /// The waves of the reader's field.
    _clock: Flex<'b>,
    _contact: Flex<'b>,
}

impl<'b> Card<'b> {
    pub fn new(
        timer: Peri<'b, TIM2>,
        dma: Dma<'b>,
        clock: Peri<'b, PA15>,
        pull: Peri<'b, PA2>,
        contact: Peri<'b, PB14>,
    ) -> Self {
        let contact = ground(contact);
        let pull = Pull::off(pull);
        let timer = Clocked::new(timer);
        let mut clock = Flex::new(clock);
        clock.set_as_af_unchecked(TIMER_2_CLOCK, AfType::input(gpio::Pull::None));
        let to = wave(wave::Output::Three, Tick::FieldWave);
        // Until there is a first pulse, it only counts.
        to.time.write_value(u32::MAX);
        to.timer.cr1().modify(|w| w.set_cen(true));
        let request = UpDma::<TIM2>::request(&*dma.first);
        // A card that turns the phase needs an entry every 16 us, and the rings hold twice as many of these.
        let plan = Waves::new(Tick::FieldWave, Width::Sixteen, Level::Low);
        let player = Player::new_dense(Feed { dma, request, to }, plan, Load(pull));
        Self { player, _timer: timer, _clock: clock, _contact: contact }
    }

    /// Takes the pulses that come next, but never more than 50 ms ahead.
    pub fn poll_load(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.player.poll_feed(cx, pulses)
    }

    /// Whether it had to have more pulses by now.
    pub fn is_late(&mut self, cx: &mut Context<'_>) -> bool {
        self.player.poll_left(cx, u32::MAX) == Poll::Ready(Err(Late))
    }

    /// How many waves of a field there were. It starts anywhere and goes around, and the first pulse has it start again.
    pub fn waves(&mut self) -> u32 {
        self.player.steps(|| pac::TIM2.cnt().read())
    }
}

/// What pulls at the antenna, in the hands of the timer from the first pulse on.
struct Load<'b>(Pull<'b>);

impl Connect for Load<'_> {
    fn connect(&mut self) {
        let mut pin = Flex::new(self.0.0.reborrow());
        pin.set_as_af_unchecked(TIMER_2, AfType::output(OutputType::PushPull, Speed::Low));
        core::mem::forget(pin);
    }
}
