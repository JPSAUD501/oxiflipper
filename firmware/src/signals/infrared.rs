// SPDX-License-Identifier: GPL-3.0-only

//! Infrared: what the receiver hears, and what a light sends.

use core::task::{Context, Poll};

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, Input as Contact, Level as Volts, OutputType, Pin, Pull, Speed},
    peripherals::{PA0, PA7, PB9, TIM1, TIM2},
    timer::UpDma,
};
use embassy_time::Timer;
use oxiflipper_edges::{Beat, Bursts};
use oxiflipper_ports::Late;
use oxiflipper_signal::{Carrier, Level, Pulse};

use super::{
    Clocked, Dma,
    carrier::{Output, carry},
    player::{Connect, Feed, Player},
    recorder::{Filter, Input, Recorder},
};
use crate::{
    bench::{LentPin, Silent},
    turns::hold,
};

/// TIM1 and TIM2, on all of these pins.
const TIMER: u8 = 1;

/// Hears what comes from now on. Dark for `silence` microseconds is a silence.
pub fn hear<'b>(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Peri<'b, PA0>, silence: u32) -> Recorder<'b> {
    let mut pin = Flex::new(pin);
    pin.set_as_af_unchecked(TIMER, AfType::input(Pull::None));
    // The receiver pulls the pin down while it sees light.
    let input = Input { channel: 0, high: Level::Low, filter: Filter::None, remap: 0 };
    Recorder::new(timer, dma, pin, input, silence)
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

/// Sends pulses for as long as it is there. The light is off before the first one, after the last one, and as soon as this
/// is dropped.
pub struct Sending<'b> {
    /// It goes before the timer, and lets go of the pin.
    player: Player<'b, Bursts, Lit<'b>>,
    _timer: Clocked<'b, TIM1>,
}

impl<'b> Sending<'b> {
    /// There is none for a carrier that is not from 10 kHz to 1 MHz, or never on.
    pub fn new(timer: Peri<'b, TIM1>, dma: Dma<'b>, light: Light<'b>, carrier: Carrier) -> Option<Self> {
        let beat = Beat::new(carrier)?;
        let (pin, output) = match light {
            Light::Inside(silent) => (Lit::Inside(silent.lend()), Output::Three),
            Light::Module(mut pin) => {
                hold(pin.reborrow(), Volts::Low);
                (Lit::Module(Lent(pin)), Output::One)
            }
        };
        let timer = Clocked::new(timer);
        let request = UpDma::<TIM1>::request(&*dma.first);
        let feed = Feed { dma, request, to: carry(beat, output, Level::Low) };
        Some(Self { player: Player::new(feed, Bursts::new(beat, Level::Low), pin), _timer: timer })
    }

    pub fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.player.poll_play(cx, pulses)
    }

    pub fn poll_left(&mut self, cx: &mut Context<'_>, micros: u32) -> Poll<Result<(), Late>> {
        self.player.poll_left(cx, micros)
    }
}

/// The pin of a light. It is low until the timer has it.
enum Lit<'b> {
    Inside(LentPin<'b, PB9>),
    Module(Lent<'b>),
}

impl Connect for Lit<'_> {
    fn connect(&mut self) {
        match self {
            Self::Inside(pin) => give_to_timer(pin.pin()),
            Self::Module(Lent(pin)) => give_to_timer(pin.reborrow()),
        }
    }
}

/// It stays the timer's after the borrow ends, because nothing lets go of it.
fn give_to_timer(pin: Peri<'_, impl Pin>) {
    let mut pin = Flex::new(pin);
    pin.set_as_af_unchecked(TIMER, AfType::output(OutputType::PushPull, Speed::High));
    core::mem::forget(pin);
}

/// The pin on the header. Nothing drives it any more once this is dropped.
struct Lent<'b>(Peri<'b, PA7>);

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        drop(Flex::new(self.0.reborrow()));
    }
}
