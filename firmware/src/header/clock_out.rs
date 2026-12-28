// SPDX-License-Identifier: GPL-3.0-only

//! A clock of the chip on TX, for something outside that has none of its own.

use embassy_stm32::{
    gpio::{AfType, OutputType, Speed},
    pac::{
        RCC,
        rcc::vals::{Mcopre, Mcosel, Msirange},
    },
};
use oxiflipper_header::{Divider, Parts, Pin, Source};

use super::{Claim, Header, Refusal, Wire, until, wire};
use crate::{clock, held::Held, sleep};

/// The pin has its clock until this is dropped. It would stop in the deep sleep of the chip (Read in RM0434), so there is
/// none meanwhile.
pub struct ClockOut<'h> {
    wire: Wire,
    _claim: Claim<'h>,
    _awake: Held,
}

impl<'h> ClockOut<'h> {
    pub async fn new(header: &Header<'h>, source: Source, divider: Divider) -> Result<Self, Refusal> {
        let claim = header.claim(Parts::pin(Pin::Tx))?;
        // From here on, dropping it puts everything back.
        let mut out = Self { wire: wire(Pin::Tx), _claim: claim, _awake: sleep::stay_awake() };
        out.change(source, divider).await?;
        out.wire.set_as_af_unchecked(0, AfType::output(OutputType::PushPull, Speed::VeryHigh));
        Ok(out)
    }

    /// Another one from here on. In between the pin rests for a moment.
    pub async fn change(&mut self, source: Source, divider: Divider) -> Result<(), Refusal> {
        stop();
        if let Some(range) = source.range() {
            // It takes another speed while it is off.
            cortex_m::interrupt::free(|_| {
                RCC.cr().modify(|w| w.set_msirange(Msirange::from_bits(range)));
                RCC.cr().modify(|w| w.set_msion(true));
            });
            until(|| RCC.cr().read().msirdy()).await?;
        }
        cortex_m::interrupt::free(|_| {
            // Before the clock, as RM0434 recommends.
            RCC.cfgr().modify(|w| w.set_mcopre(Mcopre::from_bits(divider as u8)));
            RCC.cfgr().modify(|w| {
                w.set_mcosel(match source {
                    Source::Crystal if clock::is_exact() => Mcosel::Lse,
                    Source::Crystal => Mcosel::Lsi1,
                    Source::Core => Mcosel::Sys,
                    _ => Mcosel::Msi,
                });
            });
        });
        Ok(())
    }
}

/// Nobody else has the oscillator: `clock.rs` turns it off at the start.
fn stop() {
    cortex_m::interrupt::free(|_| {
        RCC.cfgr().modify(|w| {
            w.set_mcosel(Mcosel::Disable);
            w.set_mcopre(Mcopre::Div1);
        });
        RCC.cr().modify(|w| w.set_msion(false));
    });
}

impl Drop for ClockOut<'_> {
    fn drop(&mut self) {
        // Before the clock stops, which can be in the middle of a pulse.
        self.wire.set_as_analog();
        stop();
    }
}
