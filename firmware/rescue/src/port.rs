// SPDX-License-Identifier: GPL-3.0-only

//! SPI2, on the wires of the display and of the SD card. The firmware has it from here too.

use super::pac::{
    SPI2,
    spi::vals::{Br, Ds, Frxth, Mstr},
};

/// What the port is on each of its pins.
pub const ON_ITS_PINS: u8 = 5;

/// Its clock is halved once, and then so many times more. The card and the display each set their own before they use the
/// wires.
pub fn set_speed(halvings: Br) {
    SPI2.cr1().modify(|w| w.set_spe(false));
    SPI2.cr2().write(|w| {
        w.set_ds(Ds::Bits8);
        w.set_frxth(Frxth::Quarter);
    });
    SPI2.cr1().write(|w| {
        w.set_mstr(Mstr::Master);
        w.set_br(halvings);
        w.set_ssm(true);
        w.set_ssi(true);
        w.set_spe(true);
    });
}

pub fn swap(byte: u8) -> u8 {
    SPI2.dr8().write_value(byte);
    while !SPI2.sr().read().rxne() {}
    SPI2.dr8().read()
}
