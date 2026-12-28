// SPDX-License-Identifier: GPL-3.0-only

//! From one program to the next.

use core::{
    slice,
    sync::atomic::{AtomicBool, Ordering},
};

use cortex_m::{asm, interrupt, peripheral::SCB};
use oxiflipper_rescue::{LARGEST_UPDATER, Mode, Page, Program};
use stm32_metapac::{FLASH, SYSCFG, syscfg::vals::MemMode};

use crate::{Keys, clock, kept, light, pins};

/// Where every firmware for the Flipper puts an updater before it starts it.
const MEMORY: *mut u8 = 0x2000_0000 as _;

/// The memory for an updater, once.
pub fn updater_room() -> Option<&'static mut [u8; LARGEST_UPDATER]> {
    static IS_TAKEN: AtomicBool = AtomicBool::new(false);
    if IS_TAKEN.swap(true, Ordering::Relaxed) {
        return None;
    }
    // SAFETY: `resident.x` keeps everything of the resident part out of it, and it is only given once.
    Some(unsafe { &mut *MEMORY.cast() })
}

/// Starts the updater that is there. Its length does not matter, because it was checked whole.
pub fn run_updater(_: &'static mut [u8; LARGEST_UPDATER]) -> ! {
    interrupt::disable();
    // SAFETY: a program with our mark is there, so it begins with its vectors. It takes nothing from this one.
    unsafe { asm::bootload(MEMORY.cast()) }
}

/// This updater as it was loaded, with its mark.
pub fn myself() -> &'static [u8] {
    unsafe extern "C" {
        /// The end of all that `cortex-m-rt` puts where the program is. `cargo bundle` puts the mark right there.
        static __veneer_limit: u8;
    }
    let length = &raw const __veneer_limit as usize - MEMORY as usize;
    // SAFETY: the updater runs from there, and what it changes was copied to another place before `main`.
    unsafe { slice::from_raw_parts(MEMORY, length + Program::MARK) }
}

/// Starts the firmware that is behind the journal, with the chip almost as after a reset.
pub fn run_firmware() -> ! {
    const VECTORS: u32 = Page::START + Page::FIRMWARE as u32 * oxiflipper_rescue::PAGE as u32;
    forget();
    // SAFETY: `Seen::has_firmware` says that vectors are there. The firmware takes nothing from this program.
    unsafe {
        (*SCB::PTR).vtor.write(VECTORS);
        asm::bootload(VECTORS as *const u32)
    }
}

/// Starts ST's bootloader, which a computer talks to over USB. It wants the chip as after a reset, so this is only for
/// right after one: before that, `restart` with [`Mode::Rom`].
pub fn run_rom() -> ! {
    const VECTORS: *const u32 = 0x1fff_0000 as _;
    // There after each start of the chip (ES0394, 2.2.9), and it would stop the bootloader from writing.
    FLASH.sr().write(|w| w.set_optverr(true));
    forget();
    SYSCFG.memrmp().modify(|w| w.set_mem_mode(MemMode::SystemFlash));
    // SAFETY: ST's program is there on every chip, and begins with its vectors.
    unsafe { asm::bootload(VECTORS) }
}

/// What this program used is as after a reset.
fn forget() {
    light::forget();
    clock::forget();
    pins::forget();
}

/// As soon as the keys are up. OK would start ST's bootloader and Left the recovery, and either is often the key that led
/// here. One that is stuck has ten seconds.
pub fn restart(mode: Mode) -> ! {
    kept::set_mode(mode);
    for _ in 0..500 {
        let keys = Keys::read();
        // A contact that opens is at rest after this.
        clock::wait(20_000);
        if keys == Keys::default() {
            break;
        }
    }
    SCB::sys_reset()
}
