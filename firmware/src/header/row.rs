// SPDX-License-Identifier: GPL-3.0-only

//! Rows of pulses and of bits on any pin that drives. TIM2 says when the pin changes, and DMA writes it, together with how
//! long it stays, so no edge waits for the core. An interrupt fills the ring again: a task would be late for bits, of
//! which half of the ring lasts only 0.16 ms.

use core::{
    cell::UnsafeCell,
    ptr::NonNull,
    sync::atomic::{
        AtomicBool, AtomicU32,
        Ordering::{Relaxed, SeqCst},
        fence,
    },
};

use embassy_stm32::{
    interrupt::{
        self, InterruptExt, Priority,
        typelevel::{DMA2_CHANNEL2, Handler},
    },
    pac::{self, bdma::vals::Dir},
    peripherals::{DMA2_CH1, TIM2},
    rcc,
    timer::UpDma,
};
use embassy_sync::waitqueue::AtomicWaker;
use oxiflipper_edges::{Entry, Is, Progress, Queue, Row};
use oxiflipper_header::{Parts, Pin};

use super::{Claim, Header, Refusal, place, soon};
use crate::{
    held::Held,
    sleep,
    turns::stop,
};

/// How many places each half of the ring has: one for the times, and one for the pins.
const RING: usize = 512;
/// How many bytes the ring takes. They begin where a word can.
pub const RING_BYTES: usize = 2 * RING * size_of::<AtomicU32>();
/// By how many entries the timer takes a time before its pin.
const AHEAD: u32 = 1;
/// The pins stay as they are, for as long as the timer can count.
const REST: Entry = Entry { time: u32::MAX, pin: 0 };
/// So that the first pulse begins with the timer and not with the start of it.
const START: Entry = Entry { time: 64, pin: 0 };
/// Filling half of the ring takes less than 0.1 ms (Assumed, from the instructions of `Row::many`), which no other driver
/// waits for. When a bit is as short as it gets, that is half of the time of the core.
const FILLS: Priority = Priority::P12;
/// The one that the bench gives this interrupt otherwise.
const OTHERWISE: Priority = Priority::P8;

struct Playing(UnsafeCell<Option<Player>>);

// SAFETY: only the interrupt touches what is in it, and `with`, which turns that interrupt off first.
unsafe impl Sync for Playing {}

static PLAYING: Playing = Playing(UnsafeCell::new(None));
static IS_ON: AtomicBool = AtomicBool::new(false);
static WAKER: AtomicWaker = AtomicWaker::new();

fn with<R>(act: impl FnOnce(&mut Option<Player>) -> R) -> R {
    interrupt::DMA2_CHANNEL2.disable();
    fence(SeqCst);
    // SAFETY: the interrupt is off, and this never runs within itself.
    let done = act(unsafe { &mut *PLAYING.0.get() });
    fence(SeqCst);
    // SAFETY: its handlers are bound, and `Fills` finds all of it as it left it.
    unsafe { interrupt::DMA2_CHANNEL2.enable() };
    done
}

/// Comes after the handler that clears what is asked.
pub struct Fills;

impl Handler<DMA2_CHANNEL2> for Fills {
    unsafe fn on_interrupt() {
        if IS_ON.load(Relaxed) {
            // SAFETY: `with` has it only while this cannot run.
            if let Some(player) = unsafe { &mut *PLAYING.0.get() } {
                player.fill();
            }
        }
    }
}

/// The bytes of a [`Row`], wherever the memory of the app is.
struct Bytes(*const [u8]);

// SAFETY: nobody writes them while a row has them.
unsafe impl Send for Bytes {}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: whoever made this keeps them for as long as there is a player.
        unsafe { &*self.0 }
    }
}

/// The memory that DMA goes round in, which is lent like the [`Bytes`].
#[derive(Clone, Copy)]
struct Ring(NonNull<[AtomicU32; RING]>);

// SAFETY: anybody may change what is atomic.
unsafe impl Send for Ring {}

impl Ring {
    /// None when it is not [`RING_BYTES`] from where a word can begin.
    fn new(memory: &mut [u8]) -> Option<Self> {
        let start = NonNull::from_mut(memory).cast::<[AtomicU32; RING]>();
        (memory.len() >= RING_BYTES && start.is_aligned()).then_some(Self(start))
    }

    const fn times(&self) -> &[AtomicU32; RING] {
        // SAFETY: whoever made this keeps the memory for as long as there is a player.
        unsafe { self.0.as_ref() }
    }

    const fn pins(&self) -> &[AtomicU32; RING] {
        // SAFETY: as above, and there is room for two of them.
        unsafe { self.0.add(1).as_ref() }
    }

    fn put(&self, (time, pin): (usize, usize), entry: Entry) {
        self.times()[time].store(entry.time, Relaxed);
        self.pins()[pin].store(entry.pin, Relaxed);
    }
}

struct Player {
    ring: Ring,
    row: Row<Bytes>,
    queue: Queue,
    /// All of it is in the ring.
    is_over: bool,
    is_late: bool,
}

impl Player {
    fn fill(&mut self) {
        self.queue.follow(to_go());
        if self.is_over || self.is_late {
            return;
        }
        if self.queue.progress() != Progress::Playing {
            self.is_late = true;
            WAKER.wake();
            return;
        }
        let room = self.queue.room() as usize;
        if room == 0 {
            return;
        }
        let start = self.queue.place(0);
        let place = |count| ((start.0 + count) % RING, (start.1 + count) % RING);
        let ring = self.ring;
        // It takes the place of the one at rest, and so it goes last: the timer sees all of it or nothing.
        let first = self.row.next();
        let mut count = 1;
        while count < room && first.is_some() {
            // As far as both go on without a break.
            let (time, pin) = place(count);
            let most = (room - count).min(RING - time.max(pin));
            count += self.row.many(&ring.times()[time..time + most], &ring.pins()[pin..pin + most]);
            if count < room {
                let Some(entry) = self.row.next() else { break };
                ring.put(place(count), entry);
                count += 1;
            }
        }
        if count < room || first.is_none() {
            self.is_over = true;
            WAKER.wake();
        }
        if let Some(first) = first {
            ring.put(place(count), REST);
            fence(SeqCst);
            ring.put(start, first);
            fence(SeqCst);
            self.queue.follow(to_go());
            self.is_late = self.queue.progress() != Progress::Playing;
            self.queue.wrote(count as u32);
        }
    }
}

/// Both channels answer to the same request, one a few beats after the other.
fn to_go() -> u32 {
    let left = |channel| pac::DMA2.ch(channel).ndtr().read().0;
    loop {
        let to_go = left(1);
        if left(0) == to_go {
            return to_go;
        }
    }
}

/// What came of a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Now {
    Plays,
    /// All of it is in the ring, and nobody says when the last pulse is over. So one looks again and again.
    Ends,
    /// Its last pulse is over.
    Over,
    /// The ring ran dry, and the pin stayed for too long as it was.
    Late,
}

/// The pin plays until this is dropped, which stops it wherever it is. There is one at a time.
pub struct OnPin<'h, M> {
    pin: Pin,
    opposite: Option<Pin>,
    /// The memory of [`Bytes`] and of the [`Ring`], which has to stay where it is when this moves. It is given back after the
    /// timer stopped.
    data: Option<[M; 2]>,
    _claim: Claim<'h>,
    _awake: Held,
}

/// The word that sets these pins of one port high and those low.
const fn word(high: u32, low: u32) -> u32 {
    high | low << 16
}

/// Whether one row can have both pins, because one word sets them.
pub const fn go_together(pin: Pin, other: Pin) -> bool {
    place(pin) / 16 == place(other) / 16
}

impl<'h, M: AsMut<[u8]>> OnPin<'h, M> {
    /// The row is the first bytes of `data`, as many as it says, and the first time it leaves out so many pulses as it says
    /// too. The ring takes [`RING_BYTES`]. `pin` has to drive, and so has `opposite`, which is always what `pin` is not. It goes out so many times `more`,
    /// and without a number until this is dropped.
    pub fn new(
        header: &Header<'h>,
        (pin, opposite): (Pin, Option<Pin>),
        data: (M, usize, usize),
        mut memory: M,
        is: Is,
        more: Option<u16>,
    ) -> Result<Self, Refusal> {
        if opposite.is_some_and(|other| !go_together(pin, other)) {
            return Err(Refusal::Unable);
        }
        let ring = Ring::new(memory.as_mut()).ok_or(Refusal::Unable)?;
        let claim = header.claim(Parts::TIMER_2)?;
        let bit = |pin: Pin| 1 << (place(pin) % 16);
        let (one, other) = (bit(pin), opposite.map_or(0, bit));
        let (mut data, length, from) = data;
        let bytes = Bytes(&raw const data.as_mut()[..length]);
        let port = [pac::GPIOA, pac::GPIOB, pac::GPIOC][usize::from(place(pin) / 16)];
        prepare(ring, port.bsrr().as_ptr() as u32);
        // From here on, dropping it stops it.
        let row = Self { pin, opposite, data: Some([data, memory]), _claim: claim, _awake: sleep::stay_awake() };
        let mut player = Player {
            ring,
            row: Row::new(bytes, is, word(one, other), word(other, one), more).from(from),
            queue: Queue::new(RING as u32, AHEAD),
            is_over: false,
            is_late: false,
        };
        ring.put(player.queue.place(0), START);
        ring.put(player.queue.place(1), REST);
        player.queue.wrote(1);
        player.fill();
        interrupt::DMA2_CHANNEL2.set_priority(FILLS);
        with(|playing| *playing = Some(player));
        IS_ON.store(true, SeqCst);
        // Each step goes around once by hand, which takes one entry.
        for _ in 0..=AHEAD {
            let before = to_go();
            pac::TIM2.egr().write(|w| w.set_ug(true));
            if !soon(|| to_go() != before) {
                return Err(Refusal::Broken);
            }
        }
        pac::TIM2.cr1().modify(|w| w.set_cen(true));
        Ok(row)
    }

    pub const fn pins(&self) -> (Pin, Option<Pin>) {
        (self.pin, self.opposite)
    }

    /// How it goes. The waker hears when it [`Ends`](Now::Ends), and when it is late.
    pub fn look(&self, waker: &core::task::Waker) -> Now {
        WAKER.register(waker);
        with(|playing| {
            let Some(player) = playing else { return Now::Over };
            player.queue.follow(to_go());
            if player.is_late {
                Now::Late
            } else if !player.is_over {
                Now::Plays
            } else if player.queue.progress() == Progress::Over {
                Now::Over
            } else {
                Now::Ends
            }
        })
    }

    /// Stops it right now, with the level that it would have left behind.
    pub fn cut(self) {
        pac::TIM2.cr1().modify(|w| w.set_cen(false));
        let last = with(|playing| playing.as_ref().and_then(|player| player.row.leaves()));
        if let Some(last) = last {
            let port = [pac::GPIOA, pac::GPIOB, pac::GPIOC][usize::from(place(self.pin) / 16)];
            port.bsrr().write_value(pac::gpio::regs::Bsrr(last));
        }
    }
}

impl<M> Drop for OnPin<'_, M> {
    fn drop(&mut self) {
        IS_ON.store(false, SeqCst);
        pac::TIM2.dier().write(|_| {});
        rcc::disable::<TIM2>();
        stop(pac::DMA2, [0, 1]);
        with(|playing| *playing = None);
        interrupt::DMA2_CHANNEL2.set_priority(OTHERWISE);
        self.data = None;
    }
}

fn prepare(ring: Ring, pins: u32) {
    for place in 0..RING {
        ring.put((place, place), REST);
    }
    stop(pac::DMA2, [0, 1]);
    rcc::enable_and_reset::<TIM2>();
    let timer = pac::TIM2;
    // A time counts from the next round on, so DMA may be late by nearly a whole pulse.
    timer.cr1().write(|w| w.set_arpe(true));
    timer.arr().write_value(u32::MAX);
    // SAFETY: only asked for its number.
    let request = UpDma::<TIM2>::request(&*unsafe { DMA2_CH1::steal() });
    pac::DMA2.ifcr().write(|w| {
        for channel in 0..2 {
            w.set_tcif(channel, true);
            w.set_htif(channel, true);
            w.set_teif(channel, true);
        }
    });
    let ways = [(ring.times(), timer.arr().as_ptr() as u32), (ring.pins(), pins)];
    for (channel, (from, to)) in ways.into_iter().enumerate() {
        // The channels of the second DMA come after the seven of the first.
        pac::DMAMUX1.ccr(7 + channel).write(|w| w.set_dmareq_id(request));
        let ch = pac::DMA2.ch(channel);
        ch.par().write_value(to);
        ch.mar().write_value(from.as_ptr() as u32);
        ch.ndtr().write(|w| w.set_ndt(RING as u32));
        ch.cr().write(|w| {
            w.set_dir(Dir::FromMemory);
            w.set_circ(true);
            w.set_minc(true);
            w.set_psize(pac::bdma::vals::Size::Bits32);
            w.set_msize(pac::bdma::vals::Size::Bits32);
            w.set_pl(pac::bdma::vals::Pl::VeryHigh);
            // The second one is done when both are.
            w.set_htie(channel == 1);
            w.set_tcie(channel == 1);
            w.set_en(true);
        });
    }
    timer.dier().write(|w| w.set_ude(true));
}
