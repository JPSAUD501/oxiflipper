// SPDX-License-Identifier: GPL-3.0-only

//! Hears what is no remote below 1 GHz: weather sensors, tires and pages.
//!
//! [`Ears`] is the port, so that who listens brings none of the receivers, and [`Listener`] is what answers it. The codes
//! of remotes have a port of their own, in `oxiflipper-codes`, because what is here can be heard and never sent.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_pocsag as pocsag;
use oxiflipper_signal::{Decoder as _, Pulse};
use oxiflipper_weather::{self as weather, Reading, Tire, TireReceiver};

/// What was heard.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a page in")]
pub enum Said {
    Weather(Reading),
    Tire(Tire),
    Page(pocsag::Heard),
}

/// What the modulation lets through, and what somebody wants of it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Wanted {
    #[default]
    Nothing,
    /// The signal is on and off.
    Amplitude { weather: bool, tires: bool },
    /// The signal is one of two frequencies, and carries pages.
    Frequency,
}

/// It takes pulses without the noise in them, as `Debounce` of `oxiflipper-codes` gives them, one signal at a time.
pub trait Ears {
    /// Starts again, and hears only this from now on.
    fn listen_for(&mut self, wanted: Wanted);

    /// What this pulse is the end of.
    fn hear(&mut self, pulse: Pulse) -> Option<Said>;

    /// Nothing came for a while, which ends what waited for more.
    fn silence(&mut self) -> Option<Said>;

    /// Some of it was lost.
    fn reset(&mut self);
}

/// All the receivers, of which only those that are wanted work.
#[derive(Clone, Default, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a receiver in")]
pub enum Listener {
    #[default]
    Nothing,
    Amplitude {
        weather: Option<weather::Receiver>,
        tires: Option<TireReceiver>,
    },
    Frequency(pocsag::Receiver),
}

impl Ears for Listener {
    fn listen_for(&mut self, wanted: Wanted) {
        *self = match wanted {
            Wanted::Nothing => Self::Nothing,
            Wanted::Amplitude { weather, tires } => {
                Self::Amplitude { weather: weather.then(weather::Receiver::new), tires: tires.then(TireReceiver::new) }
            }
            Wanted::Frequency => Self::Frequency(pocsag::Receiver::new()),
        };
    }

    fn hear(&mut self, pulse: Pulse) -> Option<Said> {
        match self {
            Self::Nothing => None,
            Self::Amplitude { weather, tires } => {
                let tire = tires.as_mut().and_then(|tires| tires.feed(pulse)).map(Said::Tire);
                let reading = weather.as_mut().and_then(|weather| weather.feed(pulse)).map(Said::Weather);
                // A tire has a sum of eight bits, and some of the others have none.
                tire.or(reading)
            }
            Self::Frequency(pages) => pages.feed(pulse).map(Said::Page),
        }
    }

    fn silence(&mut self) -> Option<Said> {
        match self {
            Self::Nothing => None,
            Self::Amplitude { weather, tires } => {
                // No message of a tire is over only now.
                tires.iter_mut().for_each(TireReceiver::reset);
                weather.as_mut().and_then(weather::Receiver::silence).map(Said::Weather)
            }
            Self::Frequency(pages) => pages.silence().map(Said::Page),
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Nothing => {}
            Self::Amplitude { weather, tires } => {
                weather.iter_mut().for_each(weather::Receiver::reset);
                tires.iter_mut().for_each(TireReceiver::reset);
            }
            Self::Frequency(pages) => pages.reset(),
        }
    }
}
