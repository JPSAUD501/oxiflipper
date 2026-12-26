// SPDX-License-Identifier: GPL-3.0-only

//! Starting again: as the firmware, as ST's bootloader, which a computer can install a firmware through, or to install a
//! package from the card.

use cortex_m::{asm, peripheral::SCB};
use embassy_stm32::pac::{FLASH, PWR, SYSCFG, syscfg::vals::MemMode};
use oxiflipper_rescue::Mode;

use crate::calendar;

/// At once, whatever goes on. Whoever has something to lose asks `platform/ending.rs`.
pub fn restart(mode: Mode) -> ! {
    keep(mode);
    asm::dsb();
    SCB::sys_reset()
}

/// How the next start is to go. The settings that upstream keeps in the same words stay.
fn keep(mode: Mode) {
    let words = mode.over(Mode::WORDS.map(calendar::kept));
    Mode::WORDS.into_iter().zip(words).for_each(|(at, word)| calendar::keep(at, word));
}

/// Goes to the bootloader when that is how the device was asked to start. It has to come before everything else, because
/// the bootloader expects the chip as it is after a reset.
pub fn obey() {
    calendar::open();
    hold_low();
    if Mode::read(Mode::WORDS.map(calendar::kept)) != Mode::Rom {
        return;
    }
    // Once is enough: the next start is ours again.
    keep(Mode::Normal);
    // Upstream found that the bootloader goes wrong when this old error is still there.
    FLASH.sr().write(|w| w.set_optverr(true));
    SYSCFG.memrmp().modify(|w| w.set_mem_mode(MemMode::SystemFlash));
    asm::dsb();
    asm::isb();
    const BOOTLOADER: *const u32 = 0x1fff_0000 as _;
    // SAFETY: ST's bootloader starts there with its table of interrupts, which the core now also finds at 0, where it looks.
    unsafe { asm::bootload(BOOTLOADER) }
}

/// Four pins send, move something or take current when they are high. A reset opens them, and no program holds them until
/// ours got that far, or at all in ST's bootloader. These resistors are not the ones of the pins, and stay on through a
/// reset (**Read** in upstream's `furi_hal_resources.c`, which has them for all but the one of RFID).
fn hold_low() {
    const MOTOR_ON_A: usize = 8;
    const SPEAKER_ON_B: usize = 8;
    const INFRARED_ON_B: usize = 9;
    const RFID_ON_B: usize = 13;
    PWR.pdcra().modify(|w| w.set_pd(MOTOR_ON_A, true));
    PWR.pdcrb().modify(|w| [SPEAKER_ON_B, INFRARED_ON_B, RFID_ON_B].into_iter().for_each(|pin| w.set_pd(pin, true)));
    PWR.cr3().modify(|w| w.set_apc(true));
}
