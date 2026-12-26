// SPDX-License-Identifier: GPL-3.0-only

//! Writes the part of the flash that is between this firmware and the pages that it keeps things in, and no other. The
//! second core reads its program from the same flash, so both take turns with it as ST says in AN5289.
//!
//! This core stands still while a page is erased, for about 22 ms, because its program is there too. So this is not for
//! the middle of something whose time counts. Whatever else waits has its turn after each page, and after each piece that
//! is written.

use core::ptr;

use cortex_m::asm;
use embassy_futures::yield_now;
use embassy_stm32::{
    Peri,
    pac::{self, FLASH as REGISTERS, flash::regs::Sr},
    peripherals::FLASH,
};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    mutex::{Mutex, MutexGuard},
};
use embassy_time::{Duration, Instant, Timer};

use crate::{
    second_core::{self, Line, SecondCore},
    semaphore::{Held, Semaphore},
};

const START: u32 = 0x0800_0000;
pub const PAGE: u32 = 4096;
/// What is written at once, and only once after a page was erased.
pub type Piece = [u8; 8];

/// In beats of the core.
const MICROSECOND: u32 = 64;
/// What upstream waits for the second core, three times as long as ST finds normal.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq, Debug, defmt::Format)]
pub enum Fault {
    /// The second core kept the flash for too long, or did not answer.
    Busy,
    SecondCore(second_core::Fault),
    /// The page was not erased before, or the flash is worn out there.
    NotWritten,
}

/// A page that nobody else has: after this firmware, and before the theme.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, defmt::Format)]
pub struct Page(u8);

impl Page {
    /// All of them, from the first.
    pub fn free() -> impl DoubleEndedIterator<Item = Self> + Clone {
        unsafe extern "C" {
            /// The end of all that `cortex-m-rt` puts in the flash.
            static __veneer_limit: u8;
            /// From memory.x. The theme and the store come after the firmware, and are never free.
            static _theme_start: u8;
        }
        let page = |address: *const u8| (address as u32 - START).div_ceil(PAGE) as u8;
        // On this device the radio stack can start before the usual place.
        let radio = REGISTERS.sfr().read().sfsa();
        (page(&raw const __veneer_limit)..page(&raw const _theme_start).min(radio)).map(Self)
    }

    pub const fn address(self) -> u32 {
        START + self.0 as u32 * PAGE
    }

    pub fn bytes(self) -> &'static [u8; PAGE as usize] {
        // SAFETY: the flash is always there to read. Who erases or writes this page has to know who reads it.
        unsafe { &*(self.address() as *const [u8; PAGE as usize]) }
    }
}

pub struct Flash(Mutex<CriticalSectionRawMutex, Peri<'static, FLASH>>);

/// The right to write, until it is dropped.
pub struct Writer<'f> {
    _turn: MutexGuard<'f, CriticalSectionRawMutex, Peri<'static, FLASH>>,
    /// While this has it, the second core does not start over in between.
    line: MutexGuard<'f, CriticalSectionRawMutex, Line>,
    _registers: Held,
}

impl Flash {
    pub const fn new(part: Peri<'static, FLASH>) -> Self {
        Self(Mutex::new(part))
    }

    /// It is [`Fault::Busy`] when the second core does not give the registers back.
    pub async fn take<'f>(&'f self, core: &'f SecondCore) -> Result<Writer<'f>, Fault> {
        let turn = self.0.lock().await;
        let line = core.line().await;
        let until = Instant::now() + PATIENCE;
        loop {
            if let Some(registers) = Semaphore::Flash.try_take() {
                return Ok(Writer { _turn: turn, line, _registers: registers });
            }
            if Instant::now() > until {
                return Err(Fault::Busy);
            }
            Timer::after_ticks(1).await;
        }
    }
}

impl Writer<'_> {
    /// Every byte of these pages becomes 0xFF.
    pub async fn erase(&mut self, pages: impl IntoIterator<Item = Page>) -> Result<(), Fault> {
        let _erasing = self.line.erasing().await.map_err(Fault::SecondCore)?;
        let _caches = Caches;
        for page in pages {
            one(|| {
                REGISTERS.cr().modify(|w| {
                    w.set_per(true);
                    w.set_pnb(page.0);
                    w.set_strt(true);
                })
            })
            .await?;
        }
        Ok(())
    }

    /// From a place in the page on, that is counted in pieces. What does not fit in the page is left out.
    pub async fn write(&mut self, page: Page, from: u32, pieces: &[Piece]) -> Result<(), Fault> {
        const PIECE: u32 = size_of::<Piece>() as u32;
        let _caches = Caches;
        for (at, piece) in (from..PAGE / PIECE).zip(pieces) {
            let place = (page.address() + at * PIECE) as *mut u32;
            let [a, b, c, d, e, f, g, h] = *piece;
            one(|| {
                REGISTERS.cr().modify(|w| w.set_pg(true));
                // SAFETY: the page is one that nobody runs a program from, and the place is inside of it.
                unsafe {
                    ptr::write_volatile(place, u32::from_le_bytes([a, b, c, d]));
                    asm::isb();
                    ptr::write_volatile(place.add(1), u32::from_le_bytes([e, f, g, h]));
                }
            })
            .await?;
        }
        Ok(())
    }
}

/// Erases or writes one thing, when neither the second core nor its radio needs the flash. Only for a [`Writer`].
async fn one(start: impl FnOnce()) -> Result<(), Fault> {
    let until = Instant::now() + PATIENCE;
    let mut start = Some(start);
    loop {
        // It can take a break of its own, and says so here.
        if !REGISTERS.sr().read().pesd() {
            let turn = cortex_m::interrupt::free(|_| {
                // Nothing can come between this look and the start.
                let free = Semaphore::FlashNotForRadio.is_free().then(|| Semaphore::FlashNotForUs.try_take());
                let turn = free.flatten()?;
                let start = start.take()?;
                unlock();
                REGISTERS.sr().write_value(ERRORS);
                start();
                Some(turn)
            });
            if let Some(turn) = turn {
                let result = finish(turn);
                yield_now().await;
                return result;
            }
        }
        if Instant::now() > until {
            return Err(Fault::Busy);
        }
        Timer::after_ticks(1).await;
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

fn finish(turn: Held) -> Result<(), Fault> {
    // The flash does not answer meanwhile, so this core waits here whatever is written.
    let status = loop {
        let status = REGISTERS.sr().read();
        if !status.bsy() && !status.cfgbsy() {
            break status;
        }
    };
    drop(turn);
    // The second core gets a microsecond to take it, before the next one (ST's `hsem_map.h`).
    asm::delay(MICROSECOND);
    REGISTERS.cr().modify(|w| {
        w.set_pg(false);
        w.set_per(false);
        w.set_lock(true);
    });
    if status.0 & ERRORS.0 == 0 { Ok(()) } else { Err(Fault::NotWritten) }
}

fn unlock() {
    if REGISTERS.cr().read().lock() {
        REGISTERS.keyr().write_value(0x4567_0123);
        asm::isb();
        REGISTERS.keyr().write_value(0xCDEF_89AB);
    }
}

/// They keep what was there before the flash changed, and forget it when this is dropped.
struct Caches;

impl Drop for Caches {
    fn drop(&mut self) {
        let registers = pac::FLASH.acr();
        cortex_m::interrupt::free(|_| {
            registers.modify(|w| {
                w.set_icen(false);
                w.set_dcen(false);
            });
            registers.modify(|w| {
                w.set_icrst(true);
                w.set_dcrst(true);
            });
            registers.modify(|w| {
                w.set_icrst(false);
                w.set_dcrst(false);
            });
            registers.modify(|w| {
                w.set_icen(true);
                w.set_dcen(true);
            });
        });
    }
}
