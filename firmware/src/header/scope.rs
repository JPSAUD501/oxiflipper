// SPDX-License-Identifier: GPL-3.0-only

//! What an antenna hears or plays, once more on a pin of the header, for an oscilloscope. Upstream has it only in a
//! firmware that somebody builds for it. Here it is a choice in debug mode.
//!
//! The chip makes both copies by itself, so they are neither late nor do they cost the core anything. When somebody else
//! has the pin there is no copy, and the antenna works as always.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use core::task::Poll;

use embassy_stm32::{
    gpio::{AfType, Flex, OutputType, Speed},
    pac::{
        self,
        comp::vals::{Hysteresis, Inm, PowerMode},
    },
    peripherals::{PA7, PB3},
};
use oxiflipper_header::{Parts, Pin};
use oxiflipper_ui::settings::System;

use super::{
    Lent,
    owner::{Ask, Loan},
};

/// Who has the pin, for a person who wants it for something else.
const NAME: &str = "Debug";

static IS_ON: AtomicBool = AtomicBool::new(false);

/// Makes it so, at the start and each time that the settings change, for whatever starts from then on.
pub fn apply(system: &System) {
    IS_ON.store(system.debug && system.signal_pins, Relaxed);
}

/// The antenna of 125 kHz on pin 2 (A7), as the comparator hears it.
///
/// No timer passes that signal on, and the first comparator, which hears it, reaches no pin of the header. The second one
/// does, and it can look at the input of the first one ("window mode", read in the manual of the chip).
pub struct Heard {
    _pin: Lent<'static, PA7>,
    _loan: Loan,
}

impl Heard {
    pub fn new() -> Option<Self> {
        const COMPARATOR_2: u8 = 12;

        let loan = lend(Pin::A7)?;
        let mut pin = loan.lend::<PA7>().ok()?;
        // As `signals::comparator` has the first one for the antenna.
        pac::COMP2.csr().write(|w| {
            w.set_pwrmode(PowerMode::MediumSpeed);
            w.set_inmsel(Inm::HalfVRef);
            w.set_brgen(true);
            w.set_scalen(true);
            w.set_hyst(Hysteresis::High);
            w.set_winmode(true);
            w.set_en(true);
        });
        let mut wire = Flex::new(pin.pin());
        wire.set_as_af_unchecked(COMPARATOR_2, AfType::output(OutputType::PushPull, Speed::Low));
        core::mem::forget(wire);
        Some(Self { _pin: pin, _loan: loan })
    }
}

impl Drop for Heard {
    fn drop(&mut self) {
        pac::COMP2.csr().write_value(Default::default());
    }
}

/// What a played NFC card answers, on pin 5 (B3), which is on the same port as the wire to its chip.
pub struct Played {
    _pin: Lent<'static, PB3>,
    _loan: Loan,
}

impl Played {
    pub fn new() -> Option<Self> {
        let loan = lend(Pin::B3)?;
        let mut pin = loan.lend::<PB3>().ok()?;
        let mut wire = Flex::new(pin.pin());
        wire.set_low();
        wire.set_as_output(Speed::VeryHigh);
        core::mem::forget(wire);
        Some(Self { _pin: pin, _loan: loan })
    }
}

fn lend(pin: Pin) -> Option<Loan> {
    let mut wish = IS_ON.load(Relaxed).then(|| Ask::new(NAME, Parts::pin(pin)).asleep().lend().ok()).flatten()?;
    match wish.look(None) {
        Poll::Ready(loan) => loan.ok(),
        Poll::Pending => None,
    }
}
