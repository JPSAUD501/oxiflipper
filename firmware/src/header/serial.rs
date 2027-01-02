// SPDX-License-Identifier: GPL-3.0-only

//! The two serial ports, both ways at once. What comes in goes round a ring by DMA whether somebody reads or not, and
//! [`Ear`] knows what was lost. Embassy's own driver stops at the first byte with noise, and throws away what came before.

use core::{
    alloc::Layout,
    cell::RefCell,
    future::poll_fn,
    ptr,
    sync::atomic::{AtomicPtr, AtomicU8, Ordering::Relaxed},
    task::{Context, Poll, Waker, ready},
};

use embassy_stm32::{
    gpio::{AfType, Level, OutputType, Pull, Speed},
    interrupt::{self, InterruptExt},
    pac::{
        self,
        bdma::{regs::Cr, vals as dma_vals},
        usart::{
            Usart,
            regs::{self, Icr},
            vals,
        },
    },
    peripherals::{LPUART1, USART1},
    rcc,
};
use embassy_sync::{blocking_mutex::CriticalSectionMutex, waitqueue::AtomicWaker};
use embassy_time::{Duration, Instant};
use oxiflipper_header::{Ear, Heard, Line, Pin, Registers, Unfit, Wrong};
use oxiflipper_ports::Uart;

use super::{
    Claim, Header, Loose, Parts, Refusal,
    owner::{Loan, Place, Wish},
    place, set_place,
};
use crate::{
    arena::{Arena, Block},
    held::Held,
    sleep,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    /// TX and RX.
    Usart,
    /// C1 sends and C0 hears.
    Lpuart,
}

impl From<Uart> for Which {
    fn from(uart: Uart) -> Self {
        match uart {
            Uart::First => Self::Usart,
            Uart::Second => Self::Lpuart,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ways {
    Both,
    Speaks,
    Hears,
}

/// At 115200 baud it is full after 89 ms, and at 4 Mbaud after 2.5 ms.
const RING: usize = 1024;
/// How much goes out at once.
const AT_ONCE: usize = 256;

/// What DMA writes and reads for a port. It is in the arena while that is open, and else nowhere.
struct Buffers {
    heard: [AtomicU8; RING],
    /// What goes out as soon as it can, as a ring.
    out: [AtomicU8; AT_ONCE],
}

struct State {
    ear: CriticalSectionMutex<RefCell<Ear<RING>>>,
    reader: AtomicWaker,
    speaker: AtomicWaker,
    /// The bits of a byte that are data. What is above them is the parity.
    mask: AtomicU8,
    /// What changes as soon as the last byte is out: the [`turn`] of a pin, or 0.
    after: AtomicU8,
}

impl State {
    const fn new() -> Self {
        Self {
            ear: CriticalSectionMutex::new(RefCell::new(Ear::new())),
            reader: AtomicWaker::new(),
            speaker: AtomicWaker::new(),
            mask: AtomicU8::new(0),
            after: AtomicU8::new(0),
        }
    }
}

/// That a pin goes to this level, in a byte that is not 0.
fn turn(pin: Pin, level: Level) -> u8 {
    1 + place(pin) * 2 + u8::from(level == Level::High)
}

impl State {
    /// Gives the turn back, if somebody has it. The interrupt may not have been asked for it.
    fn give_back(&self) {
        if let Some(turn) = self.after.swap(0, Relaxed).checked_sub(1) {
            set_place(turn / 2, turn % 2 != 0);
        }
    }
}

static STATES: [State; 2] = [State::new(), State::new()];
/// Those of each port that is open.
static BUFFERS: [AtomicPtr<Buffers>; 2] = [const { AtomicPtr::new(ptr::null_mut()) }; 2];

impl Which {
    pub const ALL: [Self; 2] = [Self::Usart, Self::Lpuart];

    fn state(self) -> &'static State {
        &STATES[self as usize]
    }

    /// None once the port is closed.
    fn buffers<'a>(self) -> Option<&'a Buffers> {
        // SAFETY: [`Open`] has the memory for as long as this is there, and nobody keeps what this gives: it goes no
        // further than one call of `look`, in which no port closes.
        unsafe { BUFFERS[self as usize].load(Relaxed).as_ref() }
    }

    fn registers(self) -> Usart {
        match self {
            Self::Usart => pac::USART1,
            // SAFETY: the two have the same registers in the same places, but for some that this file does not touch.
            Self::Lpuart => unsafe { Usart::from_ptr(pac::LPUART1.as_ptr()) },
        }
    }

    /// The channel for what comes in, counted from 0.
    const fn channel(self) -> usize {
        match self {
            Self::Usart => 5,
            Self::Lpuart => 6,
        }
    }

    /// The one for what goes out.
    const fn channel_out(self) -> usize {
        match self {
            Self::Usart => 4,
            Self::Lpuart => 0,
        }
    }

    const fn requests(self) -> (u8, u8) {
        match self {
            Self::Usart => (14, 15),
            Self::Lpuart => (16, 17),
        }
    }

    const fn pins(self) -> (Pin, Pin) {
        match self {
            Self::Usart => (Pin::Tx, Pin::Rx),
            Self::Lpuart => (Pin::C1, Pin::C0),
        }
    }

    /// The port with its pins.
    pub const fn parts(self) -> Parts {
        match self {
            Self::Usart => Parts::SERIAL,
            Self::Lpuart => Parts::LOW_POWER_SERIAL,
        }
    }

    /// The pin on which a module calls.
    pub const fn hears_on(self) -> Pin {
        self.pins().1
    }

    const fn function(self) -> u8 {
        match self {
            Self::Usart => 7,
            Self::Lpuart => 8,
        }
    }

    pub fn fit(self, line: Line) -> Result<Registers, Unfit> {
        match self {
            Self::Usart => line.for_usart(rcc::frequency::<USART1>().0),
            Self::Lpuart => line.for_low_power(rcc::frequency::<LPUART1>().0),
        }
    }

    /// With how many bytes fit before the ring starts over, and every round counted.
    fn with_ear<R>(self, act: impl FnOnce(&mut Ear<RING>, usize) -> R) -> R {
        self.state().ear.lock(|ear| {
            let mut ear = ear.borrow_mut();
            let channel = self.channel();
            loop {
                let left = pac::DMA1.ch(channel).ndtr().read().ndt();
                if !pac::DMA1.isr().read().tcif(channel) {
                    return act(&mut ear, left as usize);
                }
                pac::DMA1.ifcr().write(|w| w.set_tcif(channel, true));
                ear.round();
            }
        })
    }

    fn on_ring(self) {
        self.with_ear(|_, _| {});
        pac::DMA1.ifcr().write(|w| w.set_htif(self.channel(), true));
        self.state().reader.wake();
    }

    fn on_port(self) {
        let port = self.registers();
        let seen = port.isr().read();
        let asked = port.cr1().read();
        port.icr().write_value(Icr(seen.0 & CLEARED));
        for (is_so, what) in [
            (seen.pe(), Wrong::Parity),
            (seen.fe(), Wrong::Frame),
            (seen.ne() && !seen.fe(), Wrong::Noise),
            (seen.ore(), Wrong::Missed),
        ] {
            if is_so {
                self.with_ear(|ear, left| ear.wrong(what, left));
            }
        }
        if seen.idle() && asked.idleie() {
            self.with_ear(|ear, left| ear.quiet(left));
        }
        // DMA may have taken the byte that woke us by now, so there is nothing to see of it. This one is asked for again by
        // a reader that finds nothing.
        port.cr1().modify(|w| {
            w.set_rxneie(false);
            if seen.tc() {
                w.set_tcie(false);
            }
        });
        if seen.tc() && asked.tcie() {
            self.state().give_back();
            self.state().speaker.wake();
        }
        self.state().reader.wake();
    }
}

/// The flags of [`Which::on_port`]: parity, frame, noise, one that was missed, and a quiet line. The one that all is out
/// stays, because a new byte clears it.
const CLEARED: u32 = 0b1_1111;

#[embassy_stm32::interrupt]
fn USART1() {
    Which::Usart.on_port();
}

#[embassy_stm32::interrupt]
fn LPUART1() {
    Which::Lpuart.on_port();
}

#[embassy_stm32::interrupt]
fn DMA1_CHANNEL6() {
    Which::Usart.on_ring();
}

#[embassy_stm32::interrupt]
fn DMA1_CHANNEL7() {
    Which::Lpuart.on_ring();
}

/// Why a port did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    Refused(Refusal),
    Unfit(Unfit),
    /// Nothing is left of the memory for what comes in and what goes out.
    NoRoom,
}

impl From<Refusal> for Closed {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

/// What a port is told besides its [`Line`].
#[derive(Clone, Copy)]
pub struct Wiring {
    pub ways: Ways,
    /// The two pins do what the other one should.
    pub is_swapped: bool,
    /// For a wire on which both sides talk, one after the other (RS-485): a pin that is at this level from before the first
    /// bit to after the last one, and else at the other one.
    pub turns: Option<(Pin, Level)>,
}

impl Wiring {
    pub const fn plain(ways: Ways) -> Self {
        Self { ways, is_swapped: false, turns: None }
    }
}

/// A serial port that is open, until it is dropped. What comes waits in one ring until somebody [looks](Self::look), and
/// what goes out waits in another, and leaves for as long as somebody asks [`poll_out`](Self::poll_out). One that only hears
/// or only speaks leaves the pin for the other alone.
pub struct Port<'h> {
    which: Which,
    is_swapped: bool,
    line: Registers,
    waits: Waits,
    /// The first byte of the ring that is still needed, how many are on their way out from there, and how many wait behind
    /// those.
    first: u16,
    going: u16,
    waiting: u16,
    /// How many of them [`poll_send`](Self::poll_send) has to tell of.
    sends: u16,
    /// Nobody was told yet that all of it is out.
    is_new: bool,
    /// The one that says who talks, and what it is while we do.
    turns: Option<(Loose<'h>, Level)>,
    out: Option<Loose<'h>>,
    into: Option<Loose<'h>>,
    /// It has [`Buffers`] in it.
    memory: Block<'static>,
    _claim: Claim<'h>,
    /// The port needs its clock, also when who has it only waits.
    _awake: Held,
}

impl<'h> Port<'h> {
    pub fn new(header: &Header<'h>, which: Which, line: Line, wiring: Wiring) -> Result<Self, Closed> {
        let registers = which.fit(line).map_err(Closed::Unfit)?;
        let claim = header.claim(if which == Which::Usart { Parts::USART } else { Parts::LPUART })?;
        let hears = wiring.ways != Ways::Speaks;
        let (tx, rx) = which.pins();
        // The pins come before the port is on, and with their pulls, so that it takes no edge of that for a byte.
        let mut into = if hears { Some(header.pin(if wiring.is_swapped { tx } else { rx })?) } else { None };
        let turns = match wiring.turns {
            Some((pin, level)) => {
                let mut pin = header.pin(pin)?;
                pin.drive(other(level));
                Some((pin, level))
            }
            None => None,
        };
        let memory = Arena::shared().and_then(|arena| arena.block_beside(Layout::new::<Buffers>()));
        let mut memory = memory.ok_or(Closed::NoRoom)?;
        memory.bytes().fill(0);

        match which {
            Which::Usart => rcc::enable_and_reset::<USART1>(),
            Which::Lpuart => rcc::enable_and_reset::<LPUART1>(),
        }
        which.state().after.store(0, Relaxed);
        let port = which.registers();
        set_line(port, which, &registers, wiring.is_swapped);
        port.cr3().write(|w| {
            // DDRE stays off, as in upstream. So a damaged byte is dropped by the port, and DMA goes on with the next one.
            // With it on, DMA stands still until the interrupt has run, and the good bytes after it are lost.
            w.set_dmar(hears);
            w.set_eie(hears);
        });
        if let Some(pin) = &mut into {
            pin.wire.set_as_af_unchecked(which.function(), AfType::input(Pull::Up));
        }
        BUFFERS[which as usize].store(memory.start().cast().as_ptr(), Relaxed);
        if hears && let Some(buffers) = which.buffers() {
            start_ring(which, buffers);
        }
        port.cr1().modify(|w| {
            w.set_re(hears);
            w.set_peie(hears);
            w.set_idleie(hears);
            w.set_ue(true);
        });
        for vector in match which {
            Which::Usart => [interrupt::USART1, interrupt::DMA1_CHANNEL6],
            Which::Lpuart => [interrupt::LPUART1, interrupt::DMA1_CHANNEL7],
        } {
            vector.unpend();
            // SAFETY: its handler is above, and shares nothing outside of a critical section.
            unsafe { vector.enable() };
        }
        let mut open = Self {
            which,
            is_swapped: wiring.is_swapped,
            line: registers,
            waits: Waits::Nothing,
            first: 0,
            going: 0,
            waiting: 0,
            sends: 0,
            is_new: false,
            turns,
            out: None,
            into,
            memory,
            _claim: claim,
            _awake: sleep::stay_awake(),
        };
        if wiring.ways != Ways::Hears {
            open.speak(header)?;
        }
        Ok(open)
    }

    /// Sends from here on as well, and misses nothing meanwhile. Says no when somebody else has the pin.
    fn speak(&mut self, header: &Header<'h>) -> Result<(), Refusal> {
        if self.out.is_some() {
            return Ok(());
        }
        let (tx, rx) = self.which.pins();
        let mut out = header.pin(if self.is_swapped { rx } else { tx })?;
        // It rests high until the port has it, as the line does.
        out.drive(Level::High);
        let port = self.which.registers();
        port.cr3().modify(|w| w.set_dmat(true));
        cortex_m::interrupt::free(|_| port.cr1().modify(|w| w.set_te(true)));
        let does = AfType::output(OutputType::PushPull, Speed::VeryHigh);
        out.wire.set_as_af_unchecked(self.which.function(), does);
        self.out = Some(out);
        Ok(())
    }

    /// The speed that it really has, in baud.
    pub const fn speed(&self) -> u32 {
        self.line.speed
    }

    /// Another speed or format, once all that was sent is out. What is just coming in is lost.
    pub fn change(&mut self, line: Line) -> Result<(), Unfit> {
        let registers = self.which.fit(line)?;
        let port = self.which.registers();
        port.cr1().modify(|w| w.set_ue(false));
        set_line(port, self.which, &registers, self.is_swapped);
        port.cr1().modify(|w| w.set_ue(true));
        self.line = registers;
        Ok(())
    }

    /// Gives the next thing, whatever that is. Nothing is lost when nobody asks again.
    pub fn poll_hear(&mut self, context: &mut Context<'_>, buffer: &mut [u8]) -> Poll<Came> {
        loop {
            ready!(self.poll_ready(context));
            if let Some(came) = self.look(buffer) {
                return Poll::Ready(came);
            }
        }
    }

    /// As [`poll_hear`](Self::poll_hear), for who does nothing else meanwhile.
    #[allow(dead_code, reason = "only the trials wait for one port alone")]
    pub async fn hear(&mut self, buffer: &mut [u8]) -> Came {
        poll_fn(|context| self.poll_hear(context, buffer)).await
    }

    /// Waits until the last bit of all these is on the wire.
    #[allow(dead_code, reason = "only the trials wait for one port alone")]
    pub async fn send(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let Some(count) = self.say(bytes) else { return };
            bytes = &bytes[count..];
            poll_fn(|context| self.poll_out(context)).await;
        }
    }

    /// Ready when there is something to [`look`](Self::look) at. After a look that found nothing it waits again, and
    /// gathers some bytes.
    pub fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<()> {
        if self.into.is_none() {
            return Poll::Pending;
        }
        self.which.state().reader.register(context.waker());
        loop {
            let has_more = self.which.with_ear(|ear, left| ear.has_more(left));
            self.waits = match self.waits {
                Waits::Nothing if has_more => return Poll::Ready(()),
                Waits::Nothing => {
                    // One that came before that makes no interrupt any more, so it looks again.
                    self.ask(|w| w.set_rxneie(true));
                    Waits::First
                }
                Waits::First if !has_more => {
                    self.ask(|w| w.set_rxneie(true));
                    return Poll::Pending;
                }
                Waits::First => Waits::More(Instant::now() + GATHER),
                Waits::More(until) => {
                    if Instant::now() < until && !self.which.with_ear(|ear, left| ear.is_due(left)) {
                        embassy_time_driver::schedule_wake(until.as_ticks(), context.waker());
                        return Poll::Pending;
                    }
                    Waits::Nothing
                }
            };
        }
    }

    /// Has the interrupt told to tell something. It changes the same register.
    fn ask(&self, what: impl FnOnce(&mut regs::Cr1)) {
        cortex_m::interrupt::free(|_| self.which.registers().cr1().modify(what));
    }

    /// What there is now, without waiting.
    pub fn look(&mut self, buffer: &mut [u8]) -> Option<Came> {
        let mut heard = self.which.with_ear(Ear::next)?;
        if let Heard::Bytes(range) = heard {
            let mask = self.which.state().mask.load(Relaxed);
            let bytes = self.which.buffers()?.heard[range].iter().zip(buffer);
            let count = bytes.map(|(from, to)| *to = from.load(Relaxed) & mask).count();
            if self.which.with_ear(|ear, left| ear.took(count, left)) {
                return Some(Came::Bytes(count));
            }
            // The ring ran over the bytes that were just copied.
            heard = self.which.with_ear(Ear::next)?;
        }
        match heard {
            Heard::Bytes(_) => None,
            Heard::Late(count) => Some(Came::Late(count)),
            Heard::Wrong(what) => Some(Came::Wrong(what)),
            Heard::Quiet => Some(Came::Quiet),
        }
    }

    fn ring(&self) -> &[AtomicU8; AT_ONCE] {
        // SAFETY: the block is for one of these, has had zeros from the start, and is here for as long as this.
        unsafe { &self.memory.start().cast::<Buffers>().as_ref().out }
    }

    /// Says how many of the bytes there was room for. None is that it only hears.
    pub fn say(&mut self, bytes: &[u8]) -> Option<usize> {
        self.out.as_ref()?;
        let taken = self.going + self.waiting;
        if taken == 0 {
            // What comes together leaves in one piece, and not around the end.
            self.first = 0;
        }
        let (next, ring) = (usize::from(self.first + taken), self.ring());
        let count = bytes.len().min(AT_ONCE - usize::from(taken));
        for (after, byte) in bytes[..count].iter().enumerate() {
            ring[(next + after) % AT_ONCE].store(*byte, Relaxed);
        }
        self.waiting += count as u16;
        self.is_new |= count > 0;
        self.go_on();
        Some(count)
    }

    /// Ready once, when the last bit of all is out.
    pub fn poll_out(&mut self, context: &mut Context<'_>) -> Poll<()> {
        self.which.state().speaker.register(context.waker());
        self.go_on();
        if self.going == 0 && core::mem::take(&mut self.is_new) { Poll::Ready(()) } else { Poll::Pending }
    }

    /// Sends the first ones, and is ready with how many once their last bit is on the wire. It is asked with the same bytes
    /// until then. Others wait until those that somebody left halfway are out. One that only heard until now has the pin for
    /// it from here on.
    pub fn poll_send(&mut self, header: &Header<'h>, context: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        let bytes = &bytes[..bytes.len().min(AT_ONCE)];
        if bytes.is_empty() {
            return Poll::Ready(0);
        }
        if self.speak(header).is_err() {
            // The loan is lost, and who polls this hears that.
            return Poll::Pending;
        }
        loop {
            if self.sends == 0 {
                self.sends = self.say(bytes).unwrap_or_default() as u16;
            }
            ready!(self.poll_out(context));
            let count = usize::from(core::mem::take(&mut self.sends));
            if count == bytes.len() && self.ring().iter().zip(bytes).all(|(was, is)| was.load(Relaxed) == *is) {
                return Poll::Ready(count);
            }
        }
    }

    fn go_on(&mut self) {
        let (port, state) = (self.which.registers(), self.which.state());
        if self.going > 0 && pac::DMA1.ch(self.which.channel_out()).ndtr().read().ndt() == 0 && port.isr().read().tc() {
            self.first = (self.first + self.going) % AT_ONCE as u16;
            self.going = 0;
            state.give_back();
        }
        if self.going == 0 {
            // To the end of the ring, and then from its start.
            let count = self.waiting.min(AT_ONCE as u16 - self.first);
            if count == 0 {
                return;
            }
            (self.going, self.waiting) = (count, self.waiting - count);
            if let Some((pin, level)) = &mut self.turns {
                pin.set(*level);
            }
            start_out(self.which, &self.ring()[usize::from(self.first)..][..usize::from(count)]);
        }
        // The interrupt says when it is out, and gives the turn back at that bit when nothing comes after it.
        let after = self.turns.as_ref().filter(|_| self.waiting == 0);
        state.after.store(after.map_or(0, |(pin, level)| turn(pin.pin(), other(*level))), Relaxed);
        self.ask(|w| w.set_tcie(true));
    }
}

impl Drop for Port<'_> {
    fn drop(&mut self) {
        // The pins are analog right after this, because they are dropped with it.
        self.which.registers().cr1().write(|_| {});
        for channel in [self.which.channel(), self.which.channel_out()] {
            pac::DMA1.ch(channel).cr().write_value(Cr(0));
        }
        // Nothing writes to them or reads them any more, so they can go.
        BUFFERS[self.which as usize].store(ptr::null_mut(), Relaxed);
        match self.which {
            Which::Usart => rcc::disable::<USART1>(),
            Which::Lpuart => rcc::disable::<LPUART1>(),
        }
        self.which.state().after.store(0, Relaxed);
    }
}

/// The port has to be off.
fn set_line(port: Usart, which: Which, line: &Registers, is_swapped: bool) {
    which.state().mask.store(line.mask, Relaxed);
    port.presc().write(|w| w.set_prescaler(vals::Presc::from_bits(line.prescaler)));
    match which {
        Which::Usart => port.brr().write(|w| w.0 = line.divider),
        Which::Lpuart => pac::LPUART1.brr().write(|w| w.0 = line.divider),
    }
    port.cr2().write(|w| {
        w.set_stop(vals::Stop::from_bits(line.stop));
        w.set_swap(is_swapped);
    });
    port.cr1().modify(|w| {
        w.set_m0(vals::M0::from_bits(line.length & 1));
        w.set_m1(vals::M1::from_bits(line.length >> 1));
        w.set_pce(line.parity != oxiflipper_header::Parity::None);
        w.set_ps(if line.parity == oxiflipper_header::Parity::Odd { vals::Ps::Odd } else { vals::Ps::Even });
    });
}

fn start_ring(which: Which, buffers: &Buffers) {
    let channel = which.channel();
    let ch = pac::DMA1.ch(channel);
    ch.cr().write_value(Cr(0));
    pac::DMA1.ifcr().write(|w| {
        w.set_tcif(channel, true);
        w.set_htif(channel, true);
        w.set_teif(channel, true);
    });
    which.state().ear.lock(|ear| ear.replace(Ear::new()));
    pac::DMAMUX1.ccr(channel).write(|w| w.set_dmareq_id(which.requests().0));
    ch.par().write_value(which.registers().rdr().as_ptr() as u32);
    ch.mar().write_value(buffers.heard.as_ptr() as u32);
    ch.ndtr().write(|w| w.set_ndt(RING as u32));
    ch.cr().write(|w| {
        w.set_circ(true);
        w.set_minc(true);
        w.set_pl(dma_vals::Pl::VeryHigh);
        w.set_htie(true);
        w.set_tcie(true);
        w.set_en(true);
    });
}

/// What came of listening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Came {
    /// This many are at the start of the buffer.
    Bytes(usize),
    /// This many are lost, because nobody read them in time.
    Late(u32),
    /// A byte is missing here, and this is why.
    Wrong(Wrong),
    /// The line rested here.
    Quiet,
}

/// What a reader that found nothing waits for.
#[derive(Clone, Copy)]
enum Waits {
    Nothing,
    First,
    More(Instant),
}

/// How long to gather bytes after the first one, so that not each of them wakes somebody. The line says when it rests, so
/// only one that goes on and on waits this long.
const GATHER: Duration = Duration::from_millis(4);

/// Sends these, which are of the [`Buffers`] of the port. So they stay where they are until it is closed.
fn start_out(which: Which, bytes: &[AtomicU8]) {
    let (channel, port) = (which.channel_out(), which.registers());
    let ch = pac::DMA1.ch(channel);
    ch.cr().write_value(Cr(0));
    pac::DMAMUX1.ccr(channel).write(|w| w.set_dmareq_id(which.requests().1));
    ch.par().write_value(port.tdr().as_ptr() as u32);
    ch.mar().write_value(bytes.as_ptr() as u32);
    ch.ndtr().write(|w| w.set_ndt(bytes.len() as u32));
    // The flag stays from before, and what DMA writes does not clear it. RM0434 asks for this.
    port.icr().write(|w| w.set_tc(true));
    ch.cr().write(|w| {
        w.set_dir(dma_vals::Dir::FromMemory);
        w.set_minc(true);
        w.set_en(true);
    });
}

/// The pins that a serial line can have beside its two.
#[derive(Clone, Copy, Default)]
pub struct Beside {
    /// As [`Wiring::turns`].
    pub turns: Option<(Pin, Level)>,
    /// RTS and DTR.
    pub lines: Option<[Pin; 2]>,
}

impl Beside {
    pub fn parts(self) -> Parts {
        let turns = self.turns.map(|(pin, _)| pin);
        let all = turns.into_iter().chain(self.lines.into_iter().flatten());
        all.fold(Parts::NOTHING, |parts, pin| parts.and(Parts::pin(pin)))
    }
}

/// A place at a port, for who is only asked now and then. It hears, and has nothing to do with the pin that sends until
/// there is something to send. When somebody takes the port away it lets go the next time that it is asked, and has it again
/// once it is free.
pub struct Seat {
    which: Which,
    line: Line,
    beside: Beside,
    /// What RTS and DTR were told last, so that they are the same when the port is back.
    told: Option<[Level; 2]>,
    /// Dropped before the place, so that the port is off before its pins let go.
    port: Option<Port<'static>>,
    lines: Option<[Loose<'static>; 2]>,
    place: Place,
}

impl Seat {
    /// For a job that asked, by its name, for the port and what is beside it.
    pub fn new(wish: Wish, which: Which, line: Line, by: &'static str, beside: Beside) -> Self {
        let place = Place::new(wish, by, which.parts().and(beside.parts()));
        Self { which, line, beside, told: None, port: None, lines: None, place }
    }

    /// For what listens beside a job. It takes the port from what works there in the background, and not from another job.
    pub fn beside(which: Which, line: Line, by: &'static str) -> Self {
        let place = Place::beside(by, which.parts());
        Self { which, line, beside: Beside::default(), told: None, port: None, lines: None, place }
    }

    pub const fn which(&self) -> Which {
        self.which
    }

    /// All that it asks for.
    pub const fn parts(&self) -> Parts {
        self.place.parts()
    }

    /// Raises RTS and DTR to these levels, now or when it has the port.
    pub fn tell(&mut self, levels: [Level; 2]) {
        self.told = Some(levels);
        self.own(None);
        self.lines.iter_mut().flatten().zip(levels).for_each(|(line, level)| line.drive(level));
    }

    /// The port and its loan, while this has it. Else the waker hears when to look again. Who gives none comes back by
    /// itself.
    pub fn own(&mut self, waker: Option<&Waker>) -> Option<(&mut Port<'static>, &Loan)> {
        let Some(loan) = self.place.look(waker) else {
            (self.port, self.lines) = (None, None);
            return None;
        };
        if self.port.is_none() {
            let wiring = Wiring { turns: self.beside.turns, ..Wiring::plain(Ways::Hears) };
            match Port::new(loan, self.which, self.line, wiring) {
                Ok(port) => self.port = Some(port),
                Err(why) => {
                    defmt::warn!("a serial port does not open: {}", defmt::Debug2Format(&why));
                    self.place.leave();
                    return None;
                }
            }
        }
        if self.lines.is_none()
            && let (Some([rts, dtr]), Some(told)) = (self.beside.lines, self.told)
            && let (Ok(rts), Ok(dtr)) = (loan.pin(rts), loan.pin(dtr))
        {
            let lines = self.lines.insert([rts, dtr]);
            lines.iter_mut().zip(told).for_each(|(line, level)| line.drive(level));
        }
        self.port.as_mut().zip(self.place.loan())
    }

    /// Another speed or format. One that the port cannot do changes nothing.
    pub fn change(&mut self, line: Line) {
        self.line = line;
        if let Some(port) = &mut self.port
            && let Err(why) = port.change(line)
        {
            defmt::warn!("a serial port stays as it is: {}", defmt::Debug2Format(&why));
        }
    }
}

const fn other(level: Level) -> Level {
    match level {
        Level::Low => Level::High,
        Level::High => Level::Low,
    }
}
