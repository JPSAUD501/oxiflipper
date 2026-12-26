// SPDX-License-Identifier: GPL-3.0-only

//! The two radio chips inside, the CC1101 and the ST25R3916, and a CC1101 on the header. Their drivers are crates of their
//! own, and here is what those ask of the board.

use oxiflipper_cc1101::{Front, Radio, Wiring};
use oxiflipper_services::log::Level;

use crate::{bench::Bench, log};

#[expect(dead_code, reason = "no job runs yet")]
pub mod nfc;
#[expect(dead_code, reason = "no job runs yet")]
pub mod nfc_card;
pub mod outside;
pub mod spi;
pub mod subghz;

use spi::{Inside, Pause, Ready, Selected, Wires};

/// Stops both chips, whatever they were doing. A reset of the processor reaches neither of them, so one that was sending
/// when the firmware failed could go on.
///
/// It waits for nobody, and a chip that does not answer costs a few milliseconds.
#[inline(never)]
pub fn rest(bench: &mut Bench) {
    let Bench { spi, spi_clock, spi_in, spi_out, subghz_select, subghz_antenna, nfc_select, .. } = bench;

    let wires = Wires {
        spi: spi.reborrow(),
        clock: spi_clock.reborrow(),
        input: spi_in.reborrow(),
        output: spi_out.reborrow(),
    };
    let wiring = Wiring { bus: wires.for_subghz(), select: subghz_select, ready: Ready, delay: Pause };
    if let Err(why) = Radio::<Inside>::new(wiring, Front::Inside { switch: subghz_antenna }).rest() {
        log::say!(Level::Error, "start", "the Sub-GHz chip does not say that it is off: {why:?}");
    }

    let wires = Wires {
        spi: spi.reborrow(),
        clock: spi_clock.reborrow(),
        input: spi_in.reborrow(),
        output: spi_out.reborrow(),
    };
    if let Err(why) = oxiflipper_st25r3916::rest(Selected { bus: wires.for_nfc(), select: nfc_select }) {
        log::say!(Level::Error, "start", "the NFC chip does not say that it is off: {why:?}");
    }
}
