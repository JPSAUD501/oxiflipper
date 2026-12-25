// SPDX-License-Identifier: GPL-3.0-only

//! The flash, for a program that has the chip for itself. The second core has not been started when these run, so there
//! is nobody to take turns with.

use core::{
    ptr, slice,
    sync::atomic::{AtomicBool, Ordering},
};

use cortex_m::asm;
use cortex_m_rt::exception;
use oxiflipper_rescue::{Flash, NotWritten, Page, Piece, Torn};
use stm32_metapac::{FLASH, flash::regs::Sr};

pub struct Chip(());

impl Chip {
    /// Only what is really there is read until this is dropped, and nothing that was kept from before.
    pub fn take() -> Self {
        FLASH.acr().modify(|w| w.set_dcen(false));
        FLASH.acr().modify(|w| w.set_dcrst(true));
        FLASH.acr().modify(|w| w.set_dcrst(false));
        Self(())
    }
}

impl Drop for Chip {
    fn drop(&mut self) {
        // What is started next must not run from what was there before.
        FLASH.acr().modify(|w| w.set_icen(false));
        FLASH.acr().modify(|w| w.set_icrst(true));
        FLASH.acr().modify(|w| w.set_icrst(false));
        FLASH.acr().modify(|w| {
            w.set_icen(true);
            w.set_dcen(true);
        });
    }
}

impl Flash for Chip {
    fn end(&self) -> u8 {
        FLASH.sfr().read().sfsa().min(Page::COUNT)
    }

    fn read(&mut self, page: Page, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        let bytes: &[u8] =
            // SAFETY: the flash is always there to read, and this is one page of it. Nobody writes it while this is
            // borrowed, because only `self` can.
            unsafe { slice::from_raw_parts(page.address() as *const u8, oxiflipper_rescue::PAGE) };
        let bytes = bytes.get(from..).and_then(|bytes| bytes.get(..into.len())).ok_or(Torn)?;
        IS_TORN.store(false, Ordering::Relaxed);
        into.copy_from_slice(bytes);
        asm::dsb();
        asm::isb();
        if IS_TORN.load(Ordering::Relaxed) { Err(Torn) } else { Ok(()) }
    }

    fn erase(&mut self, page: Page) -> Result<(), NotWritten> {
        self.one(page, || {
            FLASH.cr().modify(|w| {
                w.set_per(true);
                w.set_pnb(page.number());
                w.set_strt(true);
            })
        })
    }

    fn write(&mut self, page: Page, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        if piece >= oxiflipper_rescue::PIECES {
            return Err(NotWritten);
        }
        let place = (page.address() as usize + piece * size_of::<Piece>()) as *mut u32;
        let [a, b, c, d, e, f, g, h] = *bytes;
        self.one(page, || {
            FLASH.cr().modify(|w| w.set_pg(true));
            // SAFETY: the place is inside of a page that is ours to write, and the chip takes these two words as one
            // write to its flash.
            unsafe {
                ptr::write_volatile(place, u32::from_le_bytes([a, b, c, d]));
                asm::isb();
                ptr::write_volatile(place.add(1), u32::from_le_bytes([e, f, g, h]));
            }
        })
    }
}

/// Every mistake that the flash can tell of. One is there after each start of the chip (ES0394, 2.2.9, as upstream has it).
const ERRORS: Sr = {
    let mut errors = Sr(0);
    errors.set_operr(true);
    errors.set_progerr(true);
    errors.set_wrperr(true);
    errors.set_pgaerr(true);
    errors.set_sizerr(true);
    errors.set_pgserr(true);
    errors.set_miserr(true);
    errors.set_fasterr(true);
    errors.set_rderr(true);
    errors.set_optverr(true);
    errors
};

impl Chip {
    /// Starts one thing and waits for its end. The lock of the option bytes is another one, and stays closed.
    fn one(&mut self, page: Page, start: impl FnOnce()) -> Result<(), NotWritten> {
        // A `Page` ends where the radio stack usually starts. On this device it can start before that.
        if page.number() >= self.end() {
            return Err(NotWritten);
        }
        let is_busy = || {
            let status = FLASH.sr().read();
            status.bsy() || status.cfgbsy()
        };
        while is_busy() {}
        if FLASH.cr().read().lock() {
            FLASH.keyr().write_value(0x4567_0123);
            FLASH.keyr().write_value(0xCDEF_89AB);
        }
        FLASH.sr().write_value(ERRORS);
        start();
        asm::dsb();
        while is_busy() {}
        let status = FLASH.sr().read();
        FLASH.cr().modify(|w| {
            w.set_pg(false);
            w.set_per(false);
            w.set_lock(true);
        });
        if status.0 & ERRORS.0 == 0 { Ok(()) } else { Err(NotWritten) }
    }
}

/// The option bytes as they are in the flash. Nothing here can write them.
pub fn options() -> [u8; 128] {
    const OPTIONS: *const [u8; 128] = 0x1fff_8000 as _;
    // SAFETY: they are always there to read.
    unsafe { OPTIONS.read_volatile() }
}

/// Two bits or more of what was read are wrong, which is what a write or an erase leaves that lost its power.
static IS_TORN: AtomicBool = AtomicBool::new(false);

#[exception]
unsafe fn NonMaskableInt() {
    if FLASH.eccr().read().eccd() {
        FLASH.eccr().modify(|w| w.set_eccd(true));
        IS_TORN.store(true, Ordering::Relaxed);
    }
}
