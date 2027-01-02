// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;

use oxiflipper_calls::{OnAir, Writer};
use oxiflipper_kit::{Band, Frequency, Refusal, Region};
use oxiflipper_ports::codes::{Name, Registers, Settings};
use oxiflipper_ports::{self as ports, Files, Limits};
use oxiflipper_sandbox::{Can, Drivers, Window, YES_OR_NO, serve};

use crate::{Air, Rules, card, parts::Trouble};

/// What the radio gives at most, in dBm (datasheet of the CC1101).
const MOST_POWER: u8 = 12;

/// The longest answer has the name and the registers of a preset, each with its length.
const ANSWER: usize = Name::LONGEST + Registers::LONGEST + 2 * size_of::<u32>() + YES_OR_NO;

const _: () = assert!(ports::Region::BANDS == Region::BANDS);

/// What answers to questions that take no hardware: where the device may send, and what there is to choose from.
pub struct Knows<'k, 'p> {
    air: &'k Air,
    rules: &'k dyn Rules,
    files: Files<'p>,
    settings: &'k mut Settings,
    /// They were read from the card.
    is_read: bool,
}

impl<'k, 'p> Knows<'k, 'p> {
    /// Nothing of what is in `settings` counts.
    pub const fn new(air: &'k Air, rules: &'k dyn Rules, files: Files<'p>, settings: &'k mut Settings) -> Self {
        Self { air, rules, files, settings, is_read: false }
    }

    /// Does what the app behind this window asks for. It goes on beside the one with the hardware.
    pub async fn serve(&mut self, window: &Window) -> Infallible {
        serve(window, self, &mut [0; ANSWER]).await
    }

    /// The band of the region, or only this frequency where the person lets the device go beyond that.
    fn may_send(&self, hertz: u32) -> Result<Band, Refusal> {
        self.rules.may_send(hertz).map_err(|barred| Trouble::from(barred).0)?;
        let bands = self.rules.region().map_or([None; Region::BANDS], |region| region.bands);
        let band = bands.into_iter().flatten().find(|band| (band.from..=band.to).contains(&hertz));
        let is_in_region = self.rules.limits() == Limits::Region;
        let anywhere = Band { from: hertz, to: hertz, power: MOST_POWER, duty: 100 };
        Ok(band.filter(|_| is_in_region).map_or(anywhere, self::band))
    }

    fn frequency(&self, at: u16) -> Option<Frequency> {
        let settings = &self.settings;
        settings.frequencies().nth(at.into()).map(|frequency| Frequency {
            frequency,
            is_first: frequency == settings.default_frequency(),
            is_hopped: settings.hopping().any(|hopped| hopped == frequency),
        })
    }

    fn put_preset(&self, at: u16, to: &mut Writer<'_>) {
        let found = self.settings.presets().nth(at.into());
        let found = found.and_then(|(name, preset)| Some((Name::new(name)?, preset)));
        to.put(found.map(|(name, _)| name));
        if let Some((_, preset)) = found {
            to.put(preset);
        }
    }
}

impl Drivers for Knows<'_, '_> {
    const CAN: Can = Can::KNOWS_AIR;

    async fn air(&mut self, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        self.air.forget_pieces();
        if !self.is_read && matches!(ask, OnAir::Frequency { .. } | OnAir::Preset { .. }) {
            card::read_settings(&mut self.files, self.settings).await;
            self.is_read = true;
        }
        match ask {
            OnAir::MaySend { frequency } => to.put(self.may_send(frequency)?),
            OnAir::Region => to.put(self.rules.region().map(region)),
            OnAir::Frequency { at } => to.put(self.frequency(at)),
            OnAir::Preset { at } => self.put_preset(at, to),
            OnAir::Mirror(None) => {}
            // The timer that hears and makes the pulses has no way to a second pin.
            _ => return Err(Refusal::NotPossible),
        }
        Ok(())
    }
}

const fn band(band: ports::Band) -> Band {
    let ports::Band { from, to, power, duty } = band;
    // The app has no number for less than 0 dBm.
    Band { from, to, power: if power < 0 { 0 } else { power as u8 }, duty }
}

fn region(region: ports::Region) -> Region {
    Region { country: region.country, bands: region.bands.map(|place| place.map(band)) }
}
