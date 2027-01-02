// SPDX-License-Identifier: GPL-3.0-only

//! Who has which pin of the header, and what the chip has for it. Whoever wants some [asks](Ask), and gets a [`Loan`] to
//! take them out of, one by one. It hears there that somebody else has them now, or that the 5 V are off, and lets go of
//! them by dropping what it has.
//!
//! This has no task. It is a table that anybody can look at, so a port that may not wait asks here too.

use core::{
    cell::RefCell,
    future::{Future, poll_fn},
    marker::PhantomData,
    ops::Deref,
    pin::Pin as Pinned,
    task::{Context, Poll, Waker},
};

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Pull, Speed},
    pac::{self, vrefbuf::vals::Hiz},
    peripherals::*,
};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::{Duration, Instant};
use oxiflipper_header::{Lending, Manner, Pin, Why};
use oxiflipper_ports::{Holder, Taken};

pub use oxiflipper_header::{Lost, Parts};

use super::{Header, five_volts::Feed};
use crate::{
    bench::Bench,
    held::Held,
    shared::Speaker,
    sleep,
    turns::{Turn, close, reset, stop},
};

/// Two ports that wait for a module, a few jobs, and what one app has open at once, which is a loan for each pin at most, and
/// one for the converter, for a line and for the 5 V.
const PLACES: usize = 21;
/// Of those ports, those jobs and that app.
const NAMES: usize = 8;

type Table = Lending<Holder, NAMES, PLACES>;

static LENDING: CriticalSectionMutex<RefCell<Table>> = CriticalSectionMutex::new(RefCell::new(Table::new()));

pub(super) fn with<R>(act: impl FnOnce(&mut Table) -> R) -> R {
    LENDING.lock(|lending| act(&mut lending.borrow_mut()))
}

/// All that the header has for itself. TX has no line, and neither have A6, B3 and C3, because theirs are the keys'.
pub struct Wires {
    pub a7: Peri<'static, PA7>,
    pub a6: Peri<'static, PA6>,
    pub a4: Peri<'static, PA4>,
    pub b3: Peri<'static, PB3>,
    pub b2: Peri<'static, PB2>,
    pub c3: Peri<'static, PC3>,
    pub swc: Peri<'static, PA14>,
    pub sio: Peri<'static, PA13>,
    pub tx: Peri<'static, PB6>,
    pub rx: Peri<'static, PB7>,
    pub c1: Peri<'static, PC1>,
    pub c0: Peri<'static, PC0>,
    /// For A4, C1, C0, and for RX or A7, which have the same number.
    pub lines: (Peri<'static, EXTI4>, Peri<'static, EXTI1>, Peri<'static, EXTI0>, Peri<'static, EXTI7>),
    pub low_power_timer_2: Peri<'static, LPTIM2>,
    pub converter: Peri<'static, ADC1>,
    /// The voltage that the converter compares with.
    pub reference: Peri<'static, VREFBUF>,
    pub serial: Peri<'static, USART1>,
    pub serial_dma: (Peri<'static, DMA1_CH5>, Peri<'static, DMA1_CH6>),
    pub low_power_serial: Peri<'static, LPUART1>,
    pub low_power_serial_dma: (Peri<'static, DMA1_CH1>, Peri<'static, DMA1_CH7>),
    pub i2c: Peri<'static, I2C3>,
}

/// From here on they are lent. Whoever has a loan makes its own out of nothing, which is right because nobody has these.
pub fn own(mut wires: Wires) {
    reset(&mut wires.low_power_timer_2);
    reset(&mut wires.converter);
    pac::VREFBUF.csr().write(|w| {
        w.set_envr(false);
        w.set_hiz(Hiz::HighZ);
    });
    rest(Parts::USART.and(Parts::LPUART).and(Parts::I2C));
    close([0, 1, 4, 7]);
    // After a reset it is an output of the four wires that a debug probe can use too. Ours has two, SWC and SIO.
    Flex::new(wires.b3.reborrow()).set_as_analog();
    for pin in [Pin::Swc, Pin::Sio] {
        give_to_the_probe(pin);
    }
    with(Table::open);
}

/// Leaves these as after a reset of the chip, wherever their driver was. A pin does that by itself.
pub(super) fn rest(parts: Parts) {
    // SAFETY: the one who calls this has them, and nobody uses them any more.
    unsafe {
        if parts.has(Parts::USART) {
            stop(pac::DMA1, [4, 5]);
            reset(&mut USART1::steal());
        }
        if parts.has(Parts::LPUART) {
            stop(pac::DMA1, [0, 6]);
            reset(&mut LPUART1::steal());
        }
        if parts.has(Parts::I2C) {
            reset(&mut I2C3::steal());
        }
    }
}

/// SWC and SIO are a debug probe's while nobody has them. It loses the chip then, so only a person who asked for these pins
/// gets them.
pub(super) fn give_to_the_probe(pin: Pin) {
    // As after a reset, and as upstream's debug mode has them.
    const DEBUG: u8 = 0;
    // SAFETY: the one who calls this has the pin.
    let (mut wire, does) = unsafe {
        if pin == Pin::Swc {
            (Flex::new(PA14::steal()), AfType::input(Pull::Down))
        } else {
            (Flex::new(PA13::steal()), AfType::output_pull(OutputType::PushPull, Speed::VeryHigh, Pull::Up))
        }
    };
    wire.set_as_af_unchecked(DEBUG, does);
    core::mem::forget(wire);
}

/// Who has one of these now, or gets it next. A port that only waits for a module lets go of it, and so it does not count.
pub fn user(parts: Parts) -> Option<Holder> {
    with(|lending| lending.user(parts).cloned())
}

pub(super) fn no_power(why: Why) {
    with(|lending| lending.no_power(why));
}

/// What a job wants of the header, and how.
#[must_use]
pub struct Ask<'n> {
    by: &'n str,
    parts: Parts,
    manner: Manner,
    is_fed: bool,
    is_asleep: bool,
}

impl<'n> Ask<'n> {
    /// With the name that a person reads when somebody else wants the same. All that the job uses at one time is best in one
    /// loan, so that it gets all or nothing.
    pub const fn new(by: &'n str, parts: Parts) -> Self {
        Self { by, parts, manner: Manner::Asks, is_fed: false, is_asleep: false }
    }

    /// The person said that whoever has them now has to go.
    pub const fn taking_over(mut self, takes_over: bool) -> Self {
        self.manner = if takes_over { Manner::TakesOver } else { Manner::Asks };
        self
    }

    /// Waits until nobody else wants them, and loses them to whoever asks. See [`Loan::stay_behind`].
    pub const fn behind(mut self) -> Self {
        self.manner = Manner::Behind;
        self
    }

    /// It needs the 5 V. They are there with the loan, and off again after it, unless somebody else wants them.
    pub const fn fed(mut self) -> Self {
        self.is_fed = true;
        self
    }

    /// The chip may sleep deeply meanwhile. A pin stays as it is then, and each driver of this module keeps the chip awake
    /// for as long as it has to be. Without this, the loan does.
    pub const fn asleep(mut self) -> Self {
        self.is_asleep = true;
        self
    }

    /// Says at once who has them, or that they will come: nobody waits for one who does not let go.
    pub fn lend(self) -> Result<Wish, Taken> {
        let Self { by, parts, manner, is_fed, is_asleep } = self;
        // The feed is first, so that a fault from before does not count for the loan.
        let feed = is_fed.then(Feed::new);
        let number = with(|lending| {
            let answer = lending.ask(Holder::of(by), parts, manner, is_fed);
            answer.map_err(|by| Taken { by: by.cloned().unwrap_or_default(), is_cable: false })
        })?;
        Ok(Wish(Some(Loan {
            header: Header { number, brings: Parts::NOTHING, _brought: PhantomData },
            _entry: Entry(number),
            feed,
            _awake: (!is_asleep).then(sleep::stay_awake),
        })))
    }
}

/// The loan is on its way: whoever had the parts lets go of them, or the 5 V come. Dropped, it is not wanted any more.
#[must_use]
pub struct Wish(Option<Loan>);

impl Future for Wish {
    type Output = Result<Loan, Lost>;

    fn poll(mut self: Pinned<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        self.look(Some(context.waker()))
    }
}

impl Wish {
    /// Whether it is there now, for a port that may not wait. Only one with a waker is told when that changes.
    pub fn look(&mut self, waker: Option<&Waker>) -> Poll<Result<Loan, Lost>> {
        let Some(loan) = &self.0 else { return Poll::Pending };
        let is_ready = with(|lending| lending.poll(loan.header.number, waker))?;
        if is_ready.is_pending() || loan.feed.as_ref().is_some_and(|feed| !feed.is_there(waker)) {
            return Poll::Pending;
        }
        self.0.take().map_or(Poll::Pending, |loan| Poll::Ready(Ok(loan)))
    }
}

/// How long to leave somebody else alone who has what one wants.
pub const AWAY: Duration = Duration::from_millis(200);

/// A place at some parts, for who is only asked now and then. When somebody takes them away it lets go the next time that
/// it is asked, and has them again once they are free.
pub struct Place {
    by: &'static str,
    parts: Parts,
    /// It lets go for whoever asks, and not only for who takes over.
    is_beside: bool,
    stage: Stage,
}

enum Stage {
    /// Somebody else has them. Asks again then.
    Away(Instant),
    Comes(Wish),
    Has(Loan),
}

impl Place {
    /// For a job that asked, by its name.
    pub const fn new(wish: Wish, by: &'static str, parts: Parts) -> Self {
        Self { by, parts, is_beside: false, stage: Stage::Comes(wish) }
    }

    /// For what goes on beside a job. It takes them from what works there in the background, and not from another job.
    pub const fn beside(by: &'static str, parts: Parts) -> Self {
        Self { by, parts, is_beside: true, stage: Stage::Away(Instant::MIN) }
    }

    pub const fn parts(&self) -> Parts {
        self.parts
    }

    /// The loan, while this has it. Else what was made of an older one has to go, and the waker hears when to look again. Who
    /// gives none comes back by itself.
    pub fn look(&mut self, waker: Option<&Waker>) -> Option<&Loan> {
        loop {
            self.stage = match &mut self.stage {
                Stage::Away(until) if Instant::now() < *until => {
                    if let Some(waker) = waker {
                        embassy_time_driver::schedule_wake(until.as_ticks(), waker);
                    }
                    return None;
                }
                Stage::Away(_) => Ask::again(self.by, self.parts).map_or_else(|_| Stage::away(), Stage::Comes),
                Stage::Comes(wish) => match wish.look(waker) {
                    Poll::Pending => return None,
                    Poll::Ready(Err(_)) => Stage::away(),
                    Poll::Ready(Ok(loan)) => {
                        if self.is_beside {
                            loan.stay_behind(true);
                        }
                        Stage::Has(loan)
                    }
                },
                Stage::Has(loan) if loan.look(waker).is_ready() => Stage::away(),
                Stage::Has(_) => break,
            }
        }
        self.loan()
    }

    /// The loan, when this had it the last time that it was asked.
    pub const fn loan(&self) -> Option<&Loan> {
        if let Stage::Has(loan) = &self.stage { Some(loan) } else { None }
    }

    /// Lets go, and asks again later: what it is for did not work.
    pub fn leave(&mut self) {
        self.stage = Stage::away();
    }
}

impl Stage {
    fn away() -> Self {
        Self::Away(Instant::now() + AWAY)
    }
}

/// These parts are the job's own, until this is dropped. What it takes out of it can be kept beside it, and may even be
/// dropped later. The next one has them when all of that is back.
pub struct Loan {
    header: Header<'static>,
    _entry: Entry,
    feed: Option<Feed>,
    _awake: Option<Held>,
}

/// One of the loans in the table.
struct Entry(u32);

impl Drop for Entry {
    fn drop(&mut self) {
        with(|lending| lending.give_back(self.0));
    }
}

impl Deref for Loan {
    type Target = Header<'static>;

    fn deref(&self) -> &Header<'static> {
        &self.header
    }
}

impl Loan {
    /// Waits until the job has to let go. It drops the loan then, and all that it took out of it.
    pub async fn lost(&self) -> Lost {
        poll_fn(|context| self.look(Some(context.waker()))).await
    }

    /// Ready once the job has to let go, for a port that may not wait. Only one with a waker is told when that changes.
    pub fn look(&self, waker: Option<&Waker>) -> Poll<Lost> {
        with(|lending| lending.poll_lost(self.header.number, waker))
    }

    /// Whether it still lets go for whoever asks. One that waited [behind](Ask::behind) stops that while it has something to
    /// do, and then the others hear its name.
    pub fn stay_behind(&self, is_behind: bool) {
        with(|lending| lending.stay_behind(self.header.number, is_behind));
    }

    /// The header with what the job brings to it. It can come later than the loan, and go before it.
    pub fn with<'b>(&self, brings: Brings<'b>) -> Header<'b> {
        Header { brings: brings.parts, ..self.header }
    }
}

/// What the radios use too, and so a job has it from elsewhere: [`Parts::BROUGHT`].
#[derive(Clone, Copy)]
pub struct Brings<'b> {
    parts: Parts,
    _bench: PhantomData<&'b ()>,
}

impl<'b> Brings<'b> {
    /// Pin 17, the infrared light, the pulses on A7, SPI, and the edges of B2, SWC and pin 17.
    pub fn bench(_bench: &'b mut Bench) -> Self {
        Self::all(Parts::OF_THE_BENCH)
    }

    pub fn speaker(_speaker: &'b mut Speaker) -> Self {
        Self::all(Parts::OF_THE_SPEAKER)
    }

    pub const fn parts(self) -> Parts {
        self.parts
    }

    fn all(parts: Parts) -> Self {
        with(|lending| lending.bring(parts));
        Self { parts, _bench: PhantomData }
    }

    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self { parts: self.parts.and(other.parts), _bench: PhantomData }
    }
}

/// The bench of a job that keeps what comes out of it right beside it, and so cannot borrow it.
pub struct HeldBench {
    parts: Parts,
    _turn: Turn<'static, Bench>,
}

impl HeldBench {
    /// # Safety
    ///
    /// All that the job makes with what this [`brings`](Self::brings) is dropped before this is.
    pub unsafe fn new(mut turn: Turn<'static, Bench>) -> Self {
        Self { parts: Brings::bench(&mut turn).parts, _turn: turn }
    }

    pub const fn brings(&self) -> Brings<'static> {
        Brings { parts: self.parts, _bench: PhantomData }
    }

    /// Whether the job has something of it, and has to keep it.
    pub fn is_used(&self) -> bool {
        with(|lending| lending.is_out(self.parts))
    }
}
