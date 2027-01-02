// SPDX-License-Identifier: GPL-3.0-only

//! Writes the part of the flash that is between this firmware and the pages that it keeps things in, and no other. The
//! second core reads its program from the same flash, so both take turns with it as ST says in AN5289.
//!
//! This core stands still while a page is erased, for about 22 ms, because its program is there too. So this is not for
//! the middle of something whose time counts. Whatever else waits has its turn after each page, and after each piece that
//! is written.

use core::{ops::Range, slice};

use cortex_m::asm;
use embassy_futures::yield_now;
use embassy_stm32::{
    Peri,
    flash::{Config, Error, Flash as Driver},
    mode::Blocking,
    pac::FLASH as REGISTERS,
    peripherals::FLASH,
};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    mutex::{Mutex, MutexGuard},
};
use embassy_time::{Duration, Instant, Timer};
pub use oxiflipper_kept::Piece;
use oxiflipper_kept::{NotWritten, Pages, Torn};
use oxiflipper_ports::Stand;
use oxiflipper_theme::Shelf;

use crate::{
    second_core::{self, Line, SecondCore},
    semaphore::{Held, Semaphore},
};

const START: u32 = 0x0800_0000;
pub const PAGE: u32 = 4096;
const PIECES: usize = PAGE as usize / size_of::<Piece>();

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
    /// All that nobody has, from the first: after this firmware, and before what the person keeps.
    #[allow(dead_code, reason = "only a trial asks how much is free")]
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
        START + self.from()
    }

    /// Counted from the start of the flash.
    const fn from(self) -> u32 {
        self.0 as u32 * PAGE
    }

    /// From this byte of the page on. It never waits.
    #[allow(dead_code, reason = "only a trial reads a page of its own")]
    pub fn read(self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        read(self.from() + from as u32, into)
    }
}

/// Counted from the start of the flash.
///
/// What a write or an erase leaves that lost its power raises an interrupt that cannot be masked when it is read. Embassy
/// has the one handler for that. It hands the error to whoever reads with its driver, and takes any other for a mistake of
/// ours. So nothing reads such a place in another way.
fn read(from: u32, into: &mut [u8]) -> Result<(), Torn> {
    // What is right beside a torn piece can be read, but the cache would get both at once.
    let set_cache = |is_on| cortex_m::interrupt::free(|_| REGISTERS.acr().modify(|w| w.set_dcen(is_on)));
    set_cache(false);
    // SAFETY: a read changes nothing for whoever has the flash, and it cannot come between the start of a write and its
    // end.
    let part = unsafe { FLASH::steal() };
    let result = driver(part).blocking_read(from, into);
    set_cache(true);
    result.map_err(|_| Torn)
}

fn driver(part: Peri<'_, FLASH>) -> Driver<'_, Blocking> {
    Driver::new_blocking(part, Config::default())
}

/// The part of a page that this firmware has no other business with, such as the journal of the updater.
#[allow(dead_code, reason = "nobody tells yet how an update went, but for a trial")]
pub fn look(page: oxiflipper_rescue::Page, from: usize, into: &mut [u8]) -> Result<(), Torn> {
    read(page.address() - START + from as u32, into)
}

/// The pages of the store, to read them. They are where every firmware of ours looks for them, and build.rs sees to it that
/// memory.x gives them to nobody else.
#[derive(Clone, Copy)]
pub struct KeptPages;

/// The same, with the right to write them, for plain code that stands here meanwhile.
pub struct KeptWriter<'w, 'f> {
    pub writer: &'w mut Writer<'f>,
    pub here: Stand<'w>,
}

/// The pages of the theme, to read them and to draw from them. They are where they are for the same reasons.
#[derive(Clone, Copy)]
pub struct ThemePages;

/// The same, with the right to write them.
pub struct ThemeWriter<'f>(pub Writer<'f>);

/// One of these pages, by its place among them.
fn one_of(pages: Range<u8>, at: usize) -> Result<Page, NotWritten> {
    let page = usize::from(pages.start) + at;
    if page < pages.end.into() { Ok(Page(page as u8)) } else { Err(NotWritten) }
}

/// One thing that is done to the flash.
#[derive(Clone, Copy)]
pub enum Change<'p> {
    /// Every byte of the page becomes 0xFF.
    Erase(Page),
    /// So many pieces after the start of the page, which was erased before.
    Write(Page, u32, &'p Piece),
}

impl<'p> Change<'p> {
    /// The page is counted from the first one of these.
    fn erase(pages: Range<u8>, at: usize) -> Result<Self, NotWritten> {
        Ok(Self::Erase(one_of(pages, at)?))
    }

    /// The piece is counted from the start of the first of these pages.
    fn write(pages: Range<u8>, at: usize, bytes: &'p Piece) -> Result<Self, NotWritten> {
        Ok(Self::Write(one_of(pages, at / PIECES)?, (at % PIECES) as u32, bytes))
    }
}

impl KeptPages {
    const ALL: Range<u8> = oxiflipper_rescue::Page::STORE;
}

impl ThemePages {
    const ALL: Range<u8> = oxiflipper_rescue::Page::THEME;
}

impl Pages for ThemePages {
    const COUNT: usize = Self::ALL.end as usize - Self::ALL.start as usize;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        read(Self::ALL.start as u32 * PAGE + from as u32, into)
    }
}

impl Shelf for ThemePages {
    fn bytes(&self) -> &'static [u8] {
        unsafe extern "C" {
            /// From memory.x.
            static _theme_start: u8;
        }
        // SAFETY: memory.x gives these pages to nobody else, and they are always there. Only a `Wardrobe` asks for them, when
        // it read every byte that it draws from. It has them written only after whoever drew from them let go.
        unsafe { slice::from_raw_parts(&raw const _theme_start, Self::COUNT * PAGE as usize) }
    }
}

impl oxiflipper_theme::Writer for ThemeWriter<'_> {
    type Pages = ThemePages;

    fn pages(&self) -> &ThemePages {
        &ThemePages
    }

    async fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        self.0.make(Change::erase(ThemePages::ALL, page)?).await.map_err(|_| NotWritten)
    }

    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        self.0.make(Change::write(ThemePages::ALL, piece, bytes)?).await.map_err(|_| NotWritten)
    }
}

impl Pages for KeptPages {
    const COUNT: usize = Self::ALL.end as usize - Self::ALL.start as usize;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        read(Self::ALL.start as u32 * PAGE + from as u32, into)
    }
}

impl KeptWriter<'_, '_> {
    fn make(&mut self, change: Change<'_>) -> Result<(), NotWritten> {
        self.here.wait(self.writer.make(change)).ok().and_then(Result::ok).ok_or(NotWritten)
    }
}

impl oxiflipper_kept::Writer for KeptWriter<'_, '_> {
    type Pages = KeptPages;

    fn pages(&self) -> &KeptPages {
        &KeptPages
    }

    fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        self.make(Change::erase(KeptPages::ALL, page)?)
    }

    fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        self.make(Change::write(KeptPages::ALL, piece, bytes)?)
    }
}

pub struct Flash(Mutex<CriticalSectionRawMutex, Peri<'static, FLASH>>);

/// The right to write, until it is dropped.
pub struct Writer<'f> {
    turn: MutexGuard<'f, CriticalSectionRawMutex, Peri<'static, FLASH>>,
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
                return Ok(Writer { turn, line, _registers: registers });
            }
            if Instant::now() > until {
                return Err(Fault::Busy);
            }
            Timer::after_ticks(1).await;
        }
    }
}

impl Writer<'_> {
    /// Does it once neither the second core nor its radio needs the flash.
    pub async fn make(&mut self, change: Change<'_>) -> Result<(), Fault> {
        let _erasing = match change {
            Change::Erase(_) => Some(self.line.erasing().await.map_err(Fault::SecondCore)?),
            Change::Write(..) => None,
        };
        let until = Instant::now() + PATIENCE;
        loop {
            if let Some(result) = change.try_now(&mut self.turn) {
                // The second core gets a microsecond to take it, before the next one (ST's `hsem_map.h`).
                asm::delay(MICROSECOND);
                yield_now().await;
                return result.map_err(|_| Fault::NotWritten);
            }
            if Instant::now() > until {
                return Err(Fault::Busy);
            }
            Timer::after_ticks(1).await;
        }
    }
}

impl Change<'_> {
    /// `None` when somebody else needs the flash right now.
    fn try_now(self, part: &mut Peri<'static, FLASH>) -> Option<Result<(), Error>> {
        // It can take a break of its own, and says so here.
        if REGISTERS.sr().read().pesd() {
            return None;
        }
        // Nothing can come between this look and the start. After that no interrupt would get far anyway until it is done,
        // because the flash gives nobody a program meanwhile.
        cortex_m::interrupt::free(|_| {
            let free = Semaphore::FlashNotForRadio.is_free().then(|| Semaphore::FlashNotForUs.try_take());
            let _turn = free.flatten()?;
            let mut driver = driver(part.reborrow());
            Some(match self {
                Self::Erase(page) => driver.blocking_erase(page.from(), page.from() + PAGE),
                Self::Write(page, piece, bytes) => {
                    driver.blocking_write(page.from() + piece * bytes.len() as u32, bytes)
                }
            })
        })
    }
}
