// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, By, Frequency, Lasts, Missing, Nature, Part, Radio, Refusal, Right, Sent, SubGhz, Tuning,
    subghz::{Name, Preset, Strength, is_frequency},
};

use super::{A_WHILE, Act, Does, Hears, Tools, length};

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
        Tools::listen(self, Part::SubGhz, Right::Radio, hears)
    }
}

impl SubGhz for Tools<'_> {
    fn send(&mut self, signal: Sent<'_>, on: &Tuning, lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::SubGhz, Right::Radio, Nature::Sends)?;
        self.check_radio(on)?;
        self.may_send(on.frequency)?;
        let (time, act) = match signal {
            Sent::Code(code) => (A_WHILE, Act::Code(*code, *on, lasts)),
            Sent::Pulses(pulses) => (length(pulses.iter().copied()), Act::Pulses(pulses.to_vec(), *on, lasts)),
            Sent::Packet(bytes) if bytes.len() <= Sent::LONGEST_PACKET => (10, Act::Packet(bytes.to_vec(), *on)),
            Sent::Packet(_) => return Err(Refusal::NotPossible),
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

    fn may_send(&mut self, frequency: u32) -> Result<(), Refusal> {
        let is_free = self.bench.region.iter().any(|band| band.contains(&frequency));
        if is_free { Ok(()) } else { Err(Refusal::NotAllowed(Ban::Region)) }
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
}
