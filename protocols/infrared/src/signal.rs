// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Decimal, Line};
use oxiflipper_signal::{self as signal, Carrier, Decoder as _, Level, Pulse};

use crate::{Decoder, Encoder, Found, Message};

/// What a button of a remote sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal<'a> {
    Known(Message),
    /// What was heard, as it was, because no protocol could read it.
    Raw(Raw<'a>),
}

/// A recording. The lengths are in microseconds, and the first is a mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Raw<'a> {
    carrier: Carrier,
    lengths: &'a [u32],
}

/// The pulses of a signal, whatever it is.
#[derive(Clone, Debug)]
pub enum Playback<'a> {
    Known(Encoder),
    Raw { lengths: &'a [u32], silence: u32, step: usize },
}

impl<'a> Raw<'a> {
    /// Upstream makes room for as many, so a longer one would not open there.
    pub const MOST: usize = 1024;

    /// The silence before it. A receiver takes what comes after so long for something new.
    const SILENCE: u32 = 180_000;

    /// None when there are no lengths, or too many. Like upstream, a frequency that the hardware cannot make becomes the
    /// nearest one that it can, and a duty that no wave has becomes a third.
    pub fn new(carrier: Carrier, lengths: &'a [u32]) -> Option<Self> {
        let carrier = Carrier {
            frequency: carrier.frequency.clamp(10_000, 1_000_000),
            duty: if matches!(carrier.duty, 1..=1_000_000) { carrier.duty } else { 330_000 },
        };
        (1..=Self::MOST).contains(&lengths.len()).then_some(Self { carrier, lengths })
    }

    pub const fn carrier(&self) -> Carrier {
        self.carrier
    }

    pub const fn lengths(&self) -> &'a [u32] {
        self.lengths
    }

    /// What a protocol makes of it, when one knows it.
    pub fn message(&self) -> Option<Message> {
        let mut decoder = Decoder::default();
        let found = self.pulses().find_map(|pulse| decoder.feed(pulse));
        found.or_else(|| decoder.silence()).map(|found| found.message)
    }

    /// Everything that a protocol makes of it, with what a held button says. What only a silence would end does not count,
    /// as it does not in Momentum.
    pub fn messages(&self) -> impl Iterator<Item = Found> {
        let mut decoder = Decoder::default();
        self.pulses().filter_map(move |pulse| decoder.feed(pulse))
    }

    /// The same when the recording has nothing else, so that all of it is in the message.
    pub fn only_message(&self) -> Option<Message> {
        /// Fewer lengths than this say nothing (Assumed).
        const SOMETHING: usize = 4;

        let mut decoder = Decoder::default();
        let (mut only, mut unread) = (None, 0);
        for pulse in self.pulses() {
            unread += 1;
            if let Some(found) = decoder.feed(pulse) {
                if only.is_some_and(|only| only != found.message) {
                    return None;
                }
                (only, unread) = (Some(found.message), 0);
            }
        }
        match decoder.silence() {
            Some(last) => (only.is_none() || only == Some(last.message)).then_some(last.message),
            None => only.filter(|_| unread < SOMETHING),
        }
    }

    fn pulses(&self) -> impl Iterator<Item = Pulse> {
        let levels = [Level::High, Level::Low].into_iter().cycle();
        self.lengths.iter().zip(levels).map(|(length, level)| Pulse::new(level, *length))
    }
}

impl<'a> Signal<'a> {
    pub const fn carrier(&self) -> Carrier {
        match self {
            Self::Known(message) => message.protocol().carrier(),
            Self::Raw(raw) => raw.carrier,
        }
    }

    pub const fn least_sends(&self) -> u32 {
        match self {
            Self::Known(message) => message.protocol().least_sends(),
            Self::Raw(_) => 1,
        }
    }

    /// See [`Encoder::new`] for the bit that is toggled. A recording has none.
    pub fn play(&self, is_toggled: bool) -> Playback<'a> {
        match self {
            Self::Known(message) => Playback::Known(Encoder::new(message, is_toggled)),
            Self::Raw(raw) => Playback::Raw { lengths: raw.lengths, silence: Raw::SILENCE, step: 0 },
        }
    }

    /// How a file has it, in the order that upstream needs.
    pub fn lines(&self, name: &'a str) -> [Line<'a>; 6] {
        let [kind, first, second, third] = match *self {
            Self::Known(message) => [
                Data::Text("parsed"),
                Data::Text(message.protocol().name()),
                Data::FourBytes(message.address().to_le_bytes()),
                Data::FourBytes(message.command().to_le_bytes()),
            ],
            Self::Raw(Raw { carrier, lengths }) => [
                Data::Text("raw"),
                Data::Number(carrier.frequency),
                Data::Decimal(Some(Decimal(carrier.duty.into()))),
                Data::Numbers(lengths),
            ],
        };
        let keys = match self {
            Self::Known(_) => ["protocol", "address", "command"],
            Self::Raw(_) => ["frequency", "duty_cycle", "data"],
        };
        [
            Line::Comment(""),
            Line::Field("name", Data::Text(name)),
            Line::Field("type", kind),
            Line::Field(keys[0], first),
            Line::Field(keys[1], second),
            Line::Field(keys[2], third),
        ]
    }
}

impl Iterator for Playback<'_> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        match self {
            Self::Known(encoder) => encoder.next(),
            Self::Raw { lengths, silence, step } => loop {
                let at = step.checked_sub(1);
                *step += 1;
                let Some(at) = at else { return Some(Pulse::low(*silence)) };
                let length = *lengths.get(at)?;
                let level = if at.is_multiple_of(2) { Level::High } else { Level::Low };
                // The space at the end is part of the silence that follows.
                if level == Level::Low && at + 1 == lengths.len() {
                    return None;
                }
                // A file may have a length of zero. The two around it are then one.
                if length > 0 {
                    return Some(Pulse::new(level, length));
                }
            },
        }
    }
}

impl signal::Encoder for Playback<'_> {
    fn again(&mut self) {
        match self {
            Self::Known(encoder) => encoder.again(),
            Self::Raw { lengths, silence, step } => {
                let space = lengths.last().filter(|_| lengths.len().is_multiple_of(2));
                *silence = Raw::SILENCE.saturating_add(space.copied().unwrap_or(0));
                *step = 0;
            }
        }
    }
}
