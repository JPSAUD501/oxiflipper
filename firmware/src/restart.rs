// SPDX-License-Identifier: GPL-3.0-only

//! Starting again: as the firmware, as ST's bootloader, which a computer can install a firmware through, or to install a
//! package from the card.

use cortex_m::{asm, peripheral::SCB};
use embassy_stm32::pac::{FLASH, GPIOB, GPIOH, IWDG, SYSCFG, gpio::vals::Idr, iwdg::vals::Key, syscfg::vals::MemMode};
use embassy_time::Timer;
use oxiflipper_rescue::Mode;

use crate::calendar;

/// How often it looks whether the keys are up, in milliseconds. A contact that opens is at rest before the next look.
const TICK: u32 = 20;

/// Whether a key is down that would choose another way to start: OK is ST's bootloader, which nothing of ours can keep the
/// chip from, and Left is our recovery.
fn leads_elsewhere() -> bool {
    GPIOH.idr().read().idr(3) == Idr::High || GPIOB.idr().read().idr(11) == Idr::Low
}

/// As soon as the person lets the key go that led here, whatever else goes on. Whoever has something to lose asks
/// `platform/ending.rs`.
pub async fn restart(mode: Mode) -> ! {
    /// One that is stuck does not keep the device from starting again.
    const LONGEST: u32 = 10_000;
    for _ in 0..LONGEST / TICK {
        let is_held = leads_elsewhere();
        Timer::after_millis(TICK.into()).await;
        if !is_held {
            break;
        }
    }
    at_once(mode)
}

/// Without a look at the keys.
pub fn at_once(mode: Mode) -> ! {
    keep(mode);
    asm::dsb();
    SCB::sys_reset()
}

/// Where nothing runs any more, after a crash. It waits for the keys as [`restart`] does, and not as long.
pub fn after_a_crash() -> ! {
    const LONGEST: u32 = 3_000;
    /// The core never runs faster.
    const BEATS: u32 = 64_000;
    for _ in 0..LONGEST / TICK {
        if !leads_elsewhere() {
            break;
        }
        // Nobody else does it now, and the watchdog would not look at the keys.
        IWDG.kr().write(|w| w.set_key(Key::Reset));
        asm::delay(TICK * BEATS);
    }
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
