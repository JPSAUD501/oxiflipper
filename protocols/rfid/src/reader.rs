// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Decoder as _, Level, Pulse};

use crate::{Card, Decoder, Demodulation};

/// Listens until a card was heard often enough to be believed.
#[derive(Clone, Debug)]
pub struct Reader {
    decoder: Decoder,
    /// The last pulse, and whether noise cut it so that the next one still belongs to it.
    held: Option<(Pulse, bool)>,
    card: Option<Card>,
    /// How often it came again.
    times: u8,
    presence: Presence,
}

impl Reader {
    /// How long the field is on before what comes from it says anything, in milliseconds.
    pub const SETTLE: u32 = 450;
    /// How long to listen one way without hearing any card before it is time to listen the other way, in milliseconds.
    pub const PATIENCE: u32 = 2000;
    /// How long the field is off in between, in milliseconds.
    pub const PAUSE: u32 = 50;
    /// Pulses up to this long are noise, in microseconds.
    pub const NOISE: u32 = 16;

    pub const fn new(demodulation: Demodulation) -> Self {
        Self { decoder: Decoder::new(demodulation), held: None, card: None, times: 0, presence: Presence::NEW }
    }

    /// Gives the card each time that it can be believed.
    ///
    /// Noise cuts a pulse in two, and here both are put together again. Upstream throws both away and with them the round.
    pub fn feed(&mut self, pulse: Pulse) -> Option<Card> {
        self.presence.feed(pulse);
        match self.held {
            Some((held, _)) if pulse.length() <= Self::NOISE => {
                self.held = Some((joined(held, pulse), pulse.level() != held.level()));
                None
            }
            Some((held, true)) if pulse.level() == held.level() => {
                self.held = Some((joined(held, pulse), false));
                None
            }
            Some((held, _)) => {
                self.held = Some((pulse, false));
                self.hear(held)
            }
            None => {
                self.held = Some((pulse, false));
                None
            }
        }
    }

    fn hear(&mut self, pulse: Pulse) -> Option<Card> {
        let card = self.decoder.feed(pulse)?;
        self.times = if self.card.replace(card) == Some(card) { self.times.saturating_add(1) } else { 0 };
        (self.times >= card.protocol().rereads()).then_some(card)
    }

    /// The card that was heard last, which may still be noise. Until there is one, the other way to listen is as good.
    pub const fn hint(&self) -> Option<Card> {
        self.card
    }

    /// Whether something changes the field, a card that is known or not.
    pub const fn is_touched(&self) -> bool {
        self.presence.is_there
    }
}

fn joined(one: Pulse, other: Pulse) -> Pulse {
    Pulse::new(one.level(), one.length().saturating_add(other.length()))
}

/// Without a card the field is always at one level but for noise. With one it is about as long at each.
#[derive(Clone, Copy, Debug)]
struct Presence {
    is_there: bool,
    pulses: u8,
    high: u32,
    all: u32,
}

impl Presence {
    const NEW: Self = Self { is_there: false, pulses: 0, high: 0, all: 0 };

    fn feed(&mut self, pulse: Pulse) {
        /// As many as upstream looks at before it says anything.
        const PULSES: u8 = 128;

        if pulse.level() == Level::High {
            self.high = self.high.saturating_add(pulse.length());
        }
        self.all = self.all.saturating_add(pulse.length());
        self.pulses += 1;
        if self.pulses == PULSES {
            let fifth = self.all / 5;
            let is_there = self.high > fifth && self.high < self.all - fifth;
            *self = Self { is_there, ..Self::NEW };
        }
    }
}
