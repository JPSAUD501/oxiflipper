// SPDX-License-Identifier: GPL-3.0-only

use std::ops::RangeInclusive;

use oxiflipper_kit::{
    Ban, Band, Buttons, By, Frequency, Lasts, Missing, Nature, Part, Pin, Pins, Radio, Refusal, Region, Right, Sent,
    SubGhz, Tuning,
    subghz::{Key, Name, Preset, Step, Strength, is_frequency},
};

use super::{A_WHILE, Act, Does, Hears, PinDoes, Tools, length};

impl Tools<'_> {
    /// Whether this radio can do it there.
    fn check_radio(&self, on: &Tuning) -> Result<(), Refusal> {
        if !is_frequency(on.frequency) {
            return Err(Refusal::NotPossible);
        }
        self.find_radio(on.radio)
    }

    fn find_radio(&self, radio: Radio) -> Result<(), Refusal> {
        if radio != Radio::Outside {
            return Ok(());
        }
        // It hangs on the pins of SPI.
        match self.bench.has_radio {
            true if self.bench.uses(Part::Spi) => Err(Refusal::InUse(By::App(Part::Spi))),
            true => Ok(()),
            false => Err(Refusal::Missing(Missing::Radio)),
        }
    }

    fn tune(&mut self, on: &Tuning, hears: Hears) -> Result<(), Refusal> {
        self.check_radio(on)?;
        if on.preset.is_for_packets() != (hears == Hears::Packets) {
            return Err(Refusal::NotPossible);
        }
        Tools::listen(self, Part::SubGhz, Right::Radio, hears)
    }
}

fn band(limits: &RangeInclusive<u32>) -> Band {
    Band { from: *limits.start(), to: *limits.end(), power: 12, duty: 10 }
}

impl SubGhz for Tools<'_> {
    fn send(&mut self, signal: Sent<'_>, on: &Tuning, lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::SubGhz, Right::Radio, Nature::Sends)?;
        self.check_radio(on)?;
        self.may_send(on.frequency)?;
        let (time, act) = match signal {
            Sent::Packet(bytes) if on.preset.is_for_packets() && bytes.len() <= Sent::LONGEST_PACKET => {
                (10, Act::Packet(bytes.to_vec(), *on))
            }
            _ if on.preset.is_for_packets() => return Err(Refusal::NotPossible),
            Sent::Code(code) => (A_WHILE, Act::Code(*code, *on, lasts)),
            Sent::Pulses(pulses) if pulses.len() <= Sent::LONGEST_PULSES => {
                (length(pulses.iter().copied()), Act::Pulses(pulses.to_vec(), *on, lasts))
            }
            Sent::Packet(_) | Sent::Pulses(_) => return Err(Refusal::NotPossible),
        };
        self.begin(Part::SubGhz, Does::Works, time, lasts, act);
        Ok(())
    }

    fn send_file(&mut self, file: &str, radio: Radio, lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::SubGhz, Right::Radio, Nature::Sends)?;
        self.find_radio(radio)?;
        self.begin(Part::SubGhz, Does::Works, A_WHILE, lasts, Act::File(Part::SubGhz, file.to_owned()));
        Ok(())
    }

    fn listen(&mut self, on: &Tuning) -> Result<(), Refusal> {
        self.tune(on, Hears::Signals)
    }

    fn listen_raw(&mut self, on: &Tuning, _: u32) -> Result<(), Refusal> {
        self.tune(on, Hears::Raw)
    }

    fn listen_for_packets(&mut self, on: &Tuning) -> Result<(), Refusal> {
        self.tune(on, Hears::Packets)
    }

    fn strength(&mut self, on: &Tuning) -> Result<Strength, Refusal> {
        self.check(Part::SubGhz, Right::Radio, Nature::Listens)?;
        self.check_radio(on)?;
        Ok((self.bench.strength)(on.frequency))
    }

    fn may_send(&mut self, frequency: u32) -> Result<Band, Refusal> {
        if !is_frequency(frequency) {
            return Err(Refusal::NotPossible);
        }
        let band = self.bench.region.iter().find(|band| band.contains(&frequency) && self.bench.country.is_some());
        let band = band.ok_or(Refusal::NotAllowed(Ban::Region))?;
        match self.bench.rests {
            Some(minutes) => Err(Refusal::NotAllowed(Ban::Airtime { minutes })),
            None => Ok(self::band(band)),
        }
    }

    fn frequency(&mut self, at: usize) -> Option<Frequency> {
        let settings = &self.bench.settings;
        settings.frequencies().nth(at).map(|frequency| Frequency {
            frequency,
            is_first: frequency == settings.default_frequency(),
            is_hopped: settings.hopping().any(|hopped| hopped == frequency),
        })
    }

    fn preset(&mut self, at: usize) -> Option<(Name, Preset)> {
        let (name, preset) = self.bench.settings.presets().nth(at)?;
        Some((Name::new(name)?, preset))
    }

    fn has(&mut self, radio: Radio) -> bool {
        self.find_radio(radio) != Err(Refusal::Missing(Missing::Radio))
    }

    fn region(&mut self) -> Option<Region> {
        let mut region = Region { country: self.bench.country?, bands: [None; Region::BANDS] };
        region.bands.iter_mut().zip(&self.bench.region).for_each(|(place, limits)| *place = Some(band(limits)));
        Some(region)
    }

    fn send_made(&mut self, on: &Tuning, lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::SubGhz, Right::Radio, Nature::Sends)?;
        self.check_radio(on)?;
        self.may_send(on.frequency)?;
        if on.preset.is_for_packets() {
            return Err(Refusal::NotPossible);
        }
        self.make(Part::SubGhz, lasts, Act::MakesRadio(*on, lasts))
    }

    fn buttons(&mut self, _: &str) -> Result<Buttons, Refusal> {
        self.check(Part::SubGhz, Right::Radio, Nature::Listens)?;
        Ok(self.bench.buttons)
    }

    fn press_file(&mut self, file: &str, key: Key, step: Step, radio: Radio, lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::SubGhz, Right::Radio, Nature::Sends)?;
        self.find_radio(radio)?;
        if key != Key::Ok && !self.bench.buttons.has(key) {
            return Err(Refusal::NotPossible);
        }
        self.begin(Part::SubGhz, Does::Works, A_WHILE, lasts, Act::PressesButton(file.to_owned(), key, step));
        Ok(())
    }

    fn mirror(&mut self, pin: Option<Pin>) -> Result<(), Refusal> {
        let before = self.bench.pins.iter().find(|(_, with)| with.does == PinDoes::Mirrors).map(|(pin, _)| *pin);
        if let Some(pin) = pin {
            self.check(Part::SubGhz, Right::Radio, Nature::Listens)?;
            self.check_pin(pin, Part::Pins)?;
            self.check(Part::Pins, Right::Pins, Nature::Serves)?;
            self.serve(Part::Pins, Right::Pins, Nature::Serves, Does::Drives, Act::Mirrors(Some(pin)))?;
        }
        if let Some(before) = before {
            Pins::release(self, before);
        }
        match pin {
            Some(pin) => self.give(pin, Part::Pins, PinDoes::Mirrors),
            None if before.is_some() => self.bench.log(self.now, Act::Mirrors(None)),
            None => {}
        }
        Ok(())
    }
}
