// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{I2cAsk, ROW, Ways, Wired};
use oxiflipper_kit::{Nature, ON_BUS, Part, Pin, Right, Rights};

use crate::guard::{Needs, Rules, Takes};

impl Rules for Wired<'_> {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let (part, nature, needs) = match self {
            Wired::Watch { .. }
            | Wired::Listen { .. }
            | Wired::Ask { .. }
            | Wired::Level(_)
            | Wired::Millivolts(_)
            | Wired::Sample { .. } => (Part::Pins, Nature::Listens, Needs::Start),
            Wired::Drive { .. } => (Part::Pins, Nature::Serves, Needs::Start),
            Wired::Set(..)
            | Wired::Oppose(..)
            | Wired::Pulses { .. }
            | Wired::Bits { .. }
            | Wired::Wave { .. }
            | Wired::Sound(_)
            | Wired::Shift { .. } => (Part::Pins, Nature::Serves, Needs::Begun),
            Wired::OpenI2c { .. } | Wired::I2c { .. } | Wired::Overhear => (Part::I2c, Nature::Listens, Needs::Start),
            Wired::OpenSpi(_) | Wired::Follow(_) => (Part::Spi, Nature::Serves, Needs::Start),
            Wired::Spi { .. } | Wired::Transfer { .. } | Wired::Reply(_) => (Part::Spi, Nature::Serves, Needs::Begun),
            Wired::OpenSerial(_, Ways::Hears, _) => (Part::Serial, Nature::Listens, Needs::Start),
            Wired::OpenSerial(_, Ways::Talks | Ways::Both, _) => (Part::Serial, Nature::Serves, Needs::Start),
            Wired::Write(..) => (Part::Serial, Nature::Serves, Needs::Begun),
            Wired::OpenOneWire(_) | Wired::OneWire { .. } | Wired::Next(_) => {
                (Part::OneWire, Nature::Listens, Needs::Start)
            }
            Wired::PowerOn | Wired::RestartPower { .. } => (Part::Power, Nature::Powers, Needs::Start),
            // To let go is always right.
            Wired::Release(_) | Wired::Close(_) | Wired::IsPowerOn => return None,
        };
        Some(Takes { part, right: Right::Pins, nature, needs })
    }

    fn is_possible(&self) -> bool {
        match self {
            Wired::Ask { low, .. } => *low <= 100_000,
            Wired::Millivolts(pin) => pin.can_measure(),
            Wired::Sample { pins, rate } => !pins.is_empty() && *rate > 0 && pins.values().all(Pin::can_measure),
            Wired::Oppose(pin, other) => pin != other,
            Wired::Wave { pin, frequency, duty } => {
                let (fastest, is_even) =
                    if *pin == Pin::Tx { (64_000_000, *duty == 500_000) } else { (32_000_000, true) };
                pin.has_wave() && is_even && (1..=fastest).contains(frequency) && *duty <= 1_000_000
            }
            Wired::Sound(pin) => matches!(pin, Pin::A7 | Pin::A4),
            Wired::Shift { speed, steps, .. } => {
                *speed > 0 && steps.values().all(|step| (1..=32).contains(&step.beats))
            }
            Wired::OpenI2c { speed } => (10_000..=1_000_000).contains(speed),
            Wired::I2c { address, steps } => {
                let (mut written, mut read) = (0, 0);
                for step in steps.as_slice() {
                    match step {
                        I2cAsk::Write(bytes) => written += bytes.len(),
                        I2cAsk::Read(count) => read += usize::from(*count),
                    }
                }
                address.is_possible() && !steps.as_slice().is_empty() && written.max(read) <= ON_BUS
            }
            Wired::OpenSpi(settings) | Wired::Follow(settings) => {
                settings.speed > 0 && (4..=16).contains(&settings.bits)
            }
            Wired::Spi { write, read, .. } => write.len().max((*read).into()) <= ROW,
            Wired::Transfer { bytes, .. } => bytes.len() <= ROW,
            Wired::OpenSerial(port, _, settings) => settings.is_possible(*port),
            Wired::OneWire { write, read } => write.len().max((*read).into()) <= ON_BUS,
            Wired::Watch { .. }
            | Wired::Listen { .. }
            | Wired::Level(_)
            | Wired::Drive { .. }
            | Wired::Set(..)
            | Wired::Pulses { .. }
            | Wired::Bits { .. }
            | Wired::Release(_)
            | Wired::Overhear
            | Wired::Reply(_)
            | Wired::Write(..)
            | Wired::Close(_)
            | Wired::OpenOneWire(_)
            | Wired::Next(_)
            | Wired::PowerOn
            | Wired::RestartPower { .. }
            | Wired::IsPowerOn => true,
        }
    }
}
