// SPDX-License-Identifier: GPL-3.0-only

//! Starting again, as the firmware or as ST's bootloader, which a computer can install a firmware through.

use cortex_m::{asm, peripheral::SCB};
use embassy_stm32::pac::{FLASH, SYSCFG, syscfg::vals::MemMode};
use oxiflipper_services::kept::{Boot, MARK, register};

use crate::calendar;

pub fn restart(boot: Boot) -> ! {
    calendar::keep_system(calendar::system().with_boot(boot));
    asm::dsb();
    SCB::sys_reset()
}

/// Goes to the bootloader when that is how the device was asked to start. It has to come before everything else, because
/// the bootloader expects the chip as it is after a reset.
pub fn obey() {
    calendar::open();
    let system = calendar::system();
    if calendar::kept(register::HEADER) & 0xffff != MARK || system.boot() == Boot::Firmware {
        return;
    }
    // Once is enough: the next start is ours again.
    calendar::keep_system(system.with_boot(Boot::Firmware));
    // Upstream found that the bootloader goes wrong when this old error is still there.
    FLASH.sr().write(|w| w.set_optverr(true));
    SYSCFG.memrmp().modify(|w| w.set_mem_mode(MemMode::SystemFlash));
    asm::dsb();
    asm::isb();
    const BOOTLOADER: *const u32 = 0x1fff_0000 as _;
    // SAFETY: ST's bootloader starts there with its table of interrupts, which the core now also finds at 0, where it looks.
    unsafe { asm::bootload(BOOTLOADER) }
}
