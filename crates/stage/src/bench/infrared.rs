// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Infrared, Lasts, Nature, Part, Refusal, Right,
    infrared::Signal,
    signal::{Carrier, Level, Pulse},
};

use super::{Act, Does, Hears, Tools, length};

impl Infrared for Tools<'_> {
    fn send(&mut self, signal: Signal<'_>, lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::Infrared, Right::Radio, Nature::Sends)?;
        let act = match signal {
            Signal::Known(message) => Act::Infrared(message, lasts),
            Signal::Raw(raw) => {
                let levels = [Level::High, Level::Low].into_iter().cycle();
                let pulses = levels.zip(raw.lengths()).map(|(level, length)| Pulse::new(level, *length)).collect();
                Act::Raw(Part::Infrared, raw.carrier(), pulses, lasts)
            }
        };
        let time = match &act {
            Act::Raw(_, _, pulses, _) => length(pulses.iter().copied()),
            _ => super::A_WHILE,
        };
        self.begin(Part::Infrared, Does::Works, time, lasts, act);
        Ok(())
    }

    fn listen(&mut self) -> Result<(), Refusal> {
        Tools::listen(self, Part::Infrared, Right::Radio, Hears::Signals)
    }

    fn listen_raw(&mut self, _: u32) -> Result<(), Refusal> {
        Tools::listen(self, Part::Infrared, Right::Radio, Hears::Raw)
    }

    fn send_made(&mut self, carrier: Carrier, lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::Infrared, Right::Radio, Nature::Sends)?;
        if !(10_000..=1_000_000).contains(&carrier.frequency) || !(1..=1_000_000).contains(&carrier.duty) {
            return Err(Refusal::NotPossible);
        }
        self.make(Part::Infrared, lasts, Act::MakesInfrared(carrier, lasts))
    }
}
