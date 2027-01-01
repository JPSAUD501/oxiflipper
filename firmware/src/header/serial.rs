// SPDX-License-Identifier: GPL-3.0-only

//! The two serial ports, both ways at once. What comes in goes round a ring by DMA whether somebody reads or not, and
//! [`Ear`] knows what was lost. Embassy's own driver stops at the first byte with noise, and throws away what came before.

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    future::{Future, poll_fn},
    pin::pin,
    ptr,
    sync::atomic::{AtomicPtr, AtomicU8, Ordering::Relaxed},
    task::{Context, Poll, Waker},
};

use embassy_stm32::{
    bind_interrupts, dma,
    gpio::{AfType, Level, OutputType, Pull, Speed},
    interrupt::{self, InterruptExt},
    pac::{
        self,
        bdma::{regs::Cr, vals as dma_vals},
        usart::{Usart, regs::Icr, vals},
    },
    peripherals::{DMA1_CH1, DMA1_CH5, LPUART1, USART1},
    rcc,
};
use embassy_sync::{blocking_mutex::CriticalSectionMutex, waitqueue::AtomicWaker};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_header::{Ear, Heard, Line, Pin, Registers, Unfit, Wrong};
use oxiflipper_ports::Uart;

use super::{
    Claim, Header, Loose, Parts, Refusal, Wire,
    owner::{Ask, Loan, Wish},
    set, wire,
};
use crate::{
    arena::{Arena, Block},
    held::Held,
    sleep,
};

bind_interrupts!(struct Interrupts {
    DMA1_CHANNEL1 => dma::InterruptHandler<DMA1_CH1>;
    DMA1_CHANNEL5 => dma::InterruptHandler<DMA1_CH5>;
});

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

impl Ways {
    fn pins(self, which: Which, is_swapped: bool) -> [Option<Pin>; 2] {
        let (tx, rx) = which.pins();
        let (tx, rx) = if is_swapped { (rx, tx) } else { (tx, rx) };
        [(self != Self::Hears).then_some(tx), (self != Self::Speaks).then_some(rx)]
    }
}

/// At 115200 baud it is full after 89 ms, and at 4 Mbaud after 2.5 ms.
const RING: usize = 1024;
/// How much goes out at once.
const AT_ONCE: usize = 256;

/// What DMA writes and reads for a port. It is in the arena while that is open, and else nowhere.
struct Buffers {
    heard: [AtomicU8; RING],
    /// What an [`Own`] sends right now, or a [`Whole`] as soon as it can.
    out: [AtomicU8; AT_ONCE],
}

struct State {
    ear: CriticalSectionMutex<RefCell<Ear<RING>>>,
    reader: AtomicWaker,
    speaker: AtomicWaker,
    /// The bits of a byte that are data. What is above them is the parity.
    mask: AtomicU8,
    /// What changes as soon as the last byte is out.
    after: CriticalSectionMutex<Cell<Option<(Pin, Level)>>>,
}

impl State {
    const fn new() -> Self {
        Self {
            ear: CriticalSectionMutex::new(RefCell::new(Ear::new())),
            reader: AtomicWaker::new(),
            speaker: AtomicWaker::new(),
            mask: AtomicU8::new(0),
            after: CriticalSectionMutex::new(Cell::new(None)),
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
            if let Some((pin, level)) = self.state().after.lock(|after| after.take()) {
                set(pin, level);
            }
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

/// A serial port that is open. Its two halves work at once. One that only hears or only speaks has no other half, and the
/// pin of that one stays free.
pub struct Port<'h, H = Hears, S = Speaks<'h>> {
    /// Dropped first, so that the port is off before its halves go.
    open: Open<'h>,
    pub hears: H,
    pub speaks: S,
}

impl<'h> Port<'h> {
    pub fn new(header: &Header<'h>, which: Which, line: Line) -> Result<Self, Closed> {
        let open = Open::new(header, which, line, Ways::Both, false)?;
        Ok(Self { open, hears: Hears::new(which), speaks: Speaks::new(which) })
    }
}

impl<'h> Port<'h, Hears, ()> {
    pub fn that_hears(header: &Header<'h>, which: Which, line: Line) -> Result<Self, Closed> {
        let open = Open::new(header, which, line, Ways::Hears, false)?;
        Ok(Self { open, hears: Hears::new(which), speaks: () })
    }
}

impl<'h> Port<'h, (), Speaks<'h>> {
    pub fn that_speaks(header: &Header<'h>, which: Which, line: Line) -> Result<Self, Closed> {
        let open = Open::new(header, which, line, Ways::Speaks, false)?;
        Ok(Self { open, hears: (), speaks: Speaks::new(which) })
    }
}

impl<H, S> Port<'_, H, S> {
    /// Another speed or format, once all that was sent is out. What is just coming in is lost.
    pub fn change(&mut self, line: Line) -> Result<(), Unfit> {
        self.open.change(line)
    }

    /// The speed that it really has, in baud.
    pub const fn speed(&self) -> u32 {
        self.open.line.speed
    }
}

/// The port itself, which is off again once this is dropped.
struct Open<'h> {
    which: Which,
    line: Registers,
    /// The two pins do what the other one should.
    is_swapped: bool,
    _pins: [Option<Wire>; 2],
    /// It has [`Buffers`] in it.
    memory: Block<'static>,
    _claim: Claim<'h>,
    /// The port needs its clock, also when who has it only waits.
    _awake: Held,
}

impl<'h> Open<'h> {
    fn new(header: &Header<'h>, which: Which, line: Line, ways: Ways, is_swapped: bool) -> Result<Self, Closed> {
        let part = if which == Which::Usart { Parts::USART } else { Parts::LPUART };
        let registers = which.fit(line).map_err(Closed::Unfit)?;
        let pins = ways.pins(which, is_swapped);
        let claim = header.claim(pins.into_iter().flatten().fold(part, |parts, pin| parts.and(Parts::pin(pin))))?;
        let does = |way| ways == Ways::Both || ways == way;

        let memory = Arena::shared().and_then(|arena| arena.block_beside(Layout::new::<Buffers>()));
        let mut memory = memory.ok_or(Closed::NoRoom)?;
        memory.bytes().fill(0);

        match which {
            Which::Usart => rcc::enable_and_reset::<USART1>(),
            Which::Lpuart => rcc::enable_and_reset::<LPUART1>(),
        }
        which.state().after.lock(|after| after.set(None));
        let port = which.registers();
        set_line(port, which, &registers, is_swapped);
        port.cr3().write(|w| {
            // DDRE stays off, as in upstream. So a damaged byte is dropped by the port, and DMA goes on with the next one.
            // With it on, DMA stands still until the interrupt has run, and the good bytes after it are lost.
            w.set_dmar(does(Ways::Hears));
            w.set_dmat(does(Ways::Speaks));
            w.set_eie(does(Ways::Hears));
        });
        // The pins come before the port is on, and with their pulls, so that it takes no edge of that for a byte.
        let pins = pins.map(|pin| pin.map(wire));
        let [mut out, mut into] = pins;
        if let Some(pin) = &mut out {
            // It rests high until the port has it, as the line does.
            pin.set_high();
            pin.set_as_output(Speed::VeryHigh);
        }
        if let Some(pin) = &mut into {
            pin.set_as_af_unchecked(which.function(), AfType::input(Pull::Up));
        }
        BUFFERS[which as usize].store(memory.start().cast().as_ptr(), Relaxed);
        if does(Ways::Hears)
            && let Some(buffers) = which.buffers()
        {
            start_ring(which, buffers);
        }
        port.cr1().modify(|w| {
            w.set_re(does(Ways::Hears));
            w.set_te(does(Ways::Speaks));
            w.set_peie(does(Ways::Hears));
            w.set_idleie(does(Ways::Hears));
            w.set_ue(true);
        });
        if let Some(pin) = &mut out {
            pin.set_as_af_unchecked(which.function(), AfType::output(OutputType::PushPull, Speed::VeryHigh));
        }
        for vector in match which {
            Which::Usart => [interrupt::USART1, interrupt::DMA1_CHANNEL6],
            Which::Lpuart => [interrupt::LPUART1, interrupt::DMA1_CHANNEL7],
        } {
            vector.unpend();
            // SAFETY: its handler is above, and shares nothing outside of a critical section.
            unsafe { vector.enable() };
        }
        Ok(Self {
            which,
            line: registers,
            is_swapped,
            _pins: [out, into],
            memory,
            _claim: claim,
            _awake: sleep::stay_awake(),
        })
    }

    fn out(&self) -> &[AtomicU8; AT_ONCE] {
        // SAFETY: the block is for one of these, has had zeros from the start, and is here for as long as this.
        unsafe { &self.memory.start().cast::<Buffers>().as_ref().out }
    }

    fn change(&mut self, line: Line) -> Result<(), Unfit> {
        let registers = self.which.fit(line)?;
        let port = self.which.registers();
        port.cr1().modify(|w| w.set_ue(false));
        set_line(port, self.which, &registers, self.is_swapped);
        port.cr1().modify(|w| w.set_ue(true));
        self.line = registers;
        Ok(())
    }
}

impl Drop for Open<'_> {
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
        if let Some((pin, level)) = self.which.state().after.lock(|after| after.take()) {
            set(pin, level);
        }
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

pub struct Hears {
    which: Which,
    waits: Waits,
}

/// What a reader that found nothing waits for.
enum Waits {
    Nothing,
    First,
    More(Timer),
}

/// How long to gather bytes after the first one, so that not each of them wakes somebody. The line says when it rests, so
/// only one that goes on and on waits this long.
const GATHER: u64 = 4;

impl Hears {
    const fn new(which: Which) -> Self {
        Self { which, waits: Waits::Nothing }
    }

    /// Waits for the next thing, whatever that is. Nothing is lost when this is dropped.
    pub async fn hear(&mut self, buffer: &mut [u8]) -> Came {
        poll_fn(|context| self.poll_hear(context, buffer)).await
    }

    /// The same for who is no future.
    pub fn poll_hear(&mut self, context: &mut Context<'_>, buffer: &mut [u8]) -> Poll<Came> {
        loop {
            if self.poll_ready(context).is_pending() {
                return Poll::Pending;
            }
            if let Some(came) = self.look(buffer) {
                return Poll::Ready(came);
            }
        }
    }

    /// Ready when there is something to [`look`](Self::look) at. After a look that found nothing it waits again, and
    /// gathers some bytes.
    pub fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<()> {
        self.which.state().reader.register(context.waker());
        loop {
            match &mut self.waits {
                Waits::Nothing => {
                    if self.which.with_ear(|ear, left| ear.has_more(left)) {
                        return Poll::Ready(());
                    }
                    self.waits = Waits::First;
                }
                Waits::First => {
                    cortex_m::interrupt::free(|_| self.which.registers().cr1().modify(|w| w.set_rxneie(true)));
                    // One that came before that makes no interrupt any more.
                    if !self.which.with_ear(|ear, left| ear.has_more(left)) {
                        return Poll::Pending;
                    }
                    self.waits = Waits::More(Timer::after_millis(GATHER));
                }
                Waits::More(timer) => {
                    let is_due = self.which.with_ear(|ear, left| ear.is_due(left));
                    if !is_due && pin!(timer).poll(context).is_pending() {
                        return Poll::Pending;
                    }
                    self.waits = Waits::Nothing;
                }
            }
        }
    }

    /// What there is now, without waiting.
    pub fn look(&mut self, buffer: &mut [u8]) -> Option<Came> {
        Some(match self.which.with_ear(Ear::next)? {
            Heard::Bytes(range) => {
                let mask = self.which.state().mask.load(Relaxed);
                let bytes = self.which.buffers()?.heard[range].iter().zip(buffer);
                let count = bytes.map(|(from, to)| *to = from.load(Relaxed) & mask).count();
                if !self.which.with_ear(|ear, left| ear.took(count, left)) {
                    return self.look_again();
                }
                Came::Bytes(count)
            }
            Heard::Late(count) => Came::Late(count),
            Heard::Wrong(what) => Came::Wrong(what),
            Heard::Quiet => Came::Quiet,
        })
    }

    /// The ring ran over the bytes that were just copied.
    fn look_again(&mut self) -> Option<Came> {
        match self.which.with_ear(Ear::next)? {
            Heard::Late(count) => Some(Came::Late(count)),
            _ => None,
        }
    }
}

/// The pins that a serial line can have beside its two.
#[derive(Clone, Copy, Default)]
pub struct Beside {
    /// As [`Speaks::take_turns`].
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

/// A port for who is no future that could borrow it, and is only asked now and then: it has its loan with it. It hears, and
/// has nothing to do with the pin that sends until there is something to send.
pub struct Own {
    /// Dropped first, so that the port is off before its pin lets go.
    port: Port<'static, Hears, ()>,
    out: Option<Loose<'static>>,
    turns: Option<(Loose<'static>, Level)>,
    lines: Option<[Loose<'static>; 2]>,
    /// How many bytes are on their way out.
    going: usize,
    loan: Loan,
}

impl Own {
    fn new(loan: Loan, which: Which, line: Line, beside: Beside) -> Result<Self, Closed> {
        let turns = match beside.turns {
            Some((pin, level)) => {
                let mut pin = loan.pin(pin)?;
                pin.drive(other(level));
                Some((pin, level))
            }
            None => None,
        };
        let port = Port::that_hears(&loan, which, line)?;
        Ok(Self { port, out: None, turns, lines: None, going: 0, loan })
    }

    /// RTS and DTR are at these from here on.
    fn tell(&mut self, pins: [Pin; 2], levels: [Level; 2]) -> Result<(), Refusal> {
        let lines = match &mut self.lines {
            Some(lines) => lines,
            none => none.insert([self.loan.pin(pins[0])?, self.loan.pin(pins[1])?]),
        };
        lines.iter_mut().zip(levels).for_each(|(line, level)| line.drive(level));
        Ok(())
    }

    /// Says who talks, and gives the turn back in the interrupt of the last bit.
    fn take_turn(&mut self) {
        let after = self.turns.as_mut().map(|(pin, level)| {
            pin.set(*level);
            (pin.pin(), other(*level))
        });
        self.port.open.which.state().after.lock(|place| place.set(after));
    }

    /// As [`Hears::poll_hear`].
    pub fn poll_hear(&mut self, context: &mut Context<'_>, buffer: &mut [u8]) -> Poll<Came> {
        self.port.hears.poll_hear(context, buffer)
    }

    /// As [`Hears::look`].
    pub fn look(&mut self, buffer: &mut [u8]) -> Option<Came> {
        self.port.hears.look(buffer)
    }

    /// Sends from here on as well, and misses nothing meanwhile. Says no when somebody else has the pin.
    fn speak_too(&mut self) -> Result<(), Refusal> {
        if self.out.is_some() {
            return Ok(());
        }
        let which = self.port.open.which;
        let mut out = self.loan.pin(which.pins().0)?;
        // It rests high until the port has it, as the line does.
        out.drive(Level::High);
        let port = which.registers();
        port.cr3().modify(|w| w.set_dmat(true));
        cortex_m::interrupt::free(|_| port.cr1().modify(|w| w.set_te(true)));
        out.wire.set_as_af_unchecked(which.function(), AfType::output(OutputType::PushPull, Speed::VeryHigh));
        self.out = Some(out);
        Ok(())
    }

    /// Sends the first ones, and is ready with how many once their last bit is on the wire. It is asked with the same bytes
    /// until then. Others wait until those that somebody left halfway are out.
    pub fn poll_say(&mut self, context: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        let which = self.port.open.which;
        let now = &bytes[..bytes.len().min(AT_ONCE)];
        if now.is_empty() {
            return Poll::Ready(0);
        }
        if self.speak_too().is_err() {
            // The loan is lost, and who polls this hears that.
            return Poll::Pending;
        }
        which.state().speaker.register(context.waker());
        loop {
            if self.going == 0 {
                for (to, from) in self.port.open.out().iter().zip(now) {
                    to.store(*from, Relaxed);
                }
                self.going = now.len();
                self.take_turn();
                start_out(which, &self.port.open.out()[..now.len()]);
            }
            let port = which.registers();
            let is_out = pac::DMA1.ch(which.channel_out()).ndtr().read().ndt() == 0 && port.isr().read().tc();
            if !is_out {
                cortex_m::interrupt::free(|_| port.cr1().modify(|w| w.set_tcie(true)));
                return Poll::Pending;
            }
            // The interrupt may not have been asked for it.
            if let Some((pin, level)) = which.state().after.lock(|after| after.take()) {
                set(pin, level);
            }
            let count = core::mem::take(&mut self.going);
            if count == now.len() && self.port.open.out().iter().zip(now).all(|(was, is)| was.load(Relaxed) == *is) {
                return Poll::Ready(count);
            }
        }
    }
}

/// A port with all that it can do, for who is no future and is only asked now and then. What it sends waits in a ring, and
/// goes out by itself for as long as somebody asks [`poll_out`](Self::poll_out).
pub struct Whole {
    /// Dropped first, so that the port is off before its pins let go.
    open: Open<'static>,
    hears: Option<Hears>,
    talks: bool,
    /// The pin that says who talks, and what it is while we do.
    turns: Option<(Loose<'static>, Level)>,
    /// The first byte of the ring that is still needed, how many are on their way out from there, and how many wait behind
    /// those.
    first: usize,
    going: usize,
    waiting: usize,
    /// Nobody was told yet that all of it is out.
    is_new: bool,
}

/// What such a port is told besides its [`Line`].
pub struct Wiring {
    pub ways: Ways,
    pub is_swapped: bool,
    /// As [`Speaks::take_turns`].
    pub turns: Option<(Pin, Level)>,
}

impl Whole {
    pub fn new(header: &Header<'static>, which: Which, line: Line, wiring: Wiring) -> Result<Self, Closed> {
        let turns = match wiring.turns {
            Some((pin, level)) => {
                let mut pin = header.pin(pin)?;
                pin.drive(other(level));
                Some((pin, level))
            }
            None => None,
        };
        let open = Open::new(header, which, line, wiring.ways, wiring.is_swapped)?;
        Ok(Self {
            open,
            hears: (wiring.ways != Ways::Speaks).then(|| Hears::new(which)),
            talks: wiring.ways != Ways::Hears,
            turns,
            first: 0,
            going: 0,
            waiting: 0,
            is_new: false,
        })
    }

    pub const fn hears(&mut self) -> Option<&mut Hears> {
        self.hears.as_mut()
    }

    /// Says how many of the bytes there was room for. None is that it only hears.
    pub fn say(&mut self, bytes: &[u8]) -> Option<usize> {
        if !self.talks {
            return None;
        }
        let out = self.open.out();
        let taken = self.going + self.waiting;
        if taken == 0 {
            // What comes together leaves in one piece, and not around the end.
            self.first = 0;
        }
        let count = bytes.len().min(AT_ONCE - taken);
        for (after, byte) in bytes[..count].iter().enumerate() {
            out[(self.first + taken + after) % AT_ONCE].store(*byte, Relaxed);
        }
        self.waiting += count;
        self.is_new |= count > 0;
        self.go_on();
        Some(count)
    }

    /// As [`Port::change`].
    pub fn change(&mut self, line: Line) -> Result<(), Unfit> {
        self.open.change(line)
    }

    /// Ready once, when the last bit of all is out.
    pub fn poll_out(&mut self, context: &mut Context<'_>) -> Poll<()> {
        let which = self.open.which;
        which.state().speaker.register(context.waker());
        self.go_on();
        if self.going == 0 && core::mem::take(&mut self.is_new) { Poll::Ready(()) } else { Poll::Pending }
    }

    fn go_on(&mut self) {
        let which = self.open.which;
        let port = which.registers();
        if self.going > 0 {
            let is_out = pac::DMA1.ch(which.channel_out()).ndtr().read().ndt() == 0 && port.isr().read().tc();
            if !is_out {
                self.when_out();
                return;
            }
            self.first = (self.first + self.going) % AT_ONCE;
            self.going = 0;
        }
        // To the end of the ring, and then from its start.
        let count = self.waiting.min(AT_ONCE - self.first);
        if count == 0 {
            return;
        }
        (self.going, self.waiting) = (count, self.waiting - count);
        which.state().after.lock(|after| after.set(None));
        if let Some((pin, level)) = &mut self.turns {
            pin.set(*level);
        }
        start_out(which, &self.open.out()[self.first..][..count]);
        self.when_out();
    }

    /// The interrupt says when it is, and gives the turn back at that bit when nothing comes after it.
    fn when_out(&self) {
        let which = self.open.which;
        let turn = self.turns.as_ref().filter(|_| self.waiting == 0);
        let turn = turn.map(|(pin, level)| (pin.pin(), other(*level)));
        which.state().after.lock(|after| after.set(turn));
        cortex_m::interrupt::free(|_| which.registers().cr1().modify(|w| w.set_tcie(true)));
    }
}

/// A place at a port, for who is only asked now and then. When somebody takes the port away it lets go the next time that
/// it is asked, and has it again once it is free.
pub struct Seat {
    which: Which,
    line: Line,
    by: &'static str,
    /// It lets go for whoever asks, and not only for who takes over.
    is_beside: bool,
    beside: Beside,
    /// What RTS and DTR were told last, so that they are the same when the port is back.
    told: Option<[Level; 2]>,
    stage: Stage,
}

enum Stage {
    /// Somebody else has it. Asks again then.
    Away(Instant),
    Comes(Wish),
    Has(Own),
}

/// How long to leave somebody else alone who has a port.
pub const AWAY: Duration = Duration::from_millis(200);

impl Seat {
    /// For a job that asked, by its name.
    pub const fn new(wish: Wish, which: Which, line: Line, by: &'static str) -> Self {
        let stage = Stage::Comes(wish);
        Self { which, line, by, is_beside: false, beside: Beside { turns: None, lines: None }, told: None, stage }
    }

    /// With more pins, which the wish is for too.
    #[must_use]
    pub fn with(mut self, beside: Beside) -> Self {
        self.beside = beside;
        self
    }

    /// For what listens beside a job. It takes the port from what works there in the background, and not from another job.
    pub const fn beside(which: Which, line: Line, by: &'static str) -> Self {
        let stage = Stage::Away(Instant::MIN);
        Self { which, line, by, is_beside: true, beside: Beside { turns: None, lines: None }, told: None, stage }
    }

    pub const fn which(&self) -> Which {
        self.which
    }

    /// All that it asks for.
    pub fn parts(&self) -> Parts {
        self.which.parts().and(self.beside.parts())
    }

    /// Raises RTS and DTR to these levels, now or when it has the port.
    pub fn tell(&mut self, levels: [Level; 2]) {
        self.told = Some(levels);
        if let Stage::Has(own) = &mut self.stage {
            tell_lines(own, self.beside, self.told);
        }
    }

    /// The port, while this has it. Else the waker hears when to look again. Who gives none comes back by itself.
    pub fn own(&mut self, waker: Option<&Waker>) -> Option<&mut Own> {
        loop {
            match &mut self.stage {
                Stage::Away(until) if Instant::now() < *until => {
                    if let Some(waker) = waker {
                        embassy_time_driver::schedule_wake(until.as_ticks(), waker);
                    }
                    return None;
                }
                Stage::Away(_) => {
                    let asked = Ask::again(self.by, self.parts());
                    self.stage = asked.map_or_else(|_| Stage::Away(Instant::now() + AWAY), Stage::Comes);
                }
                Stage::Comes(wish) => {
                    let Poll::Ready(loan) = wish.look(waker) else { return None };
                    let own = loan.ok().and_then(|loan| {
                        if self.is_beside {
                            loan.stay_behind(true);
                        }
                        let own = Own::new(loan, self.which, self.line, self.beside);
                        own.inspect_err(|why| {
                            defmt::warn!("a serial port does not open: {}", defmt::Debug2Format(why));
                        })
                        .ok()
                    });
                    let own = own.map(|mut own| {
                        tell_lines(&mut own, self.beside, self.told);
                        own
                    });
                    self.stage = own.map_or_else(|| Stage::Away(Instant::now() + AWAY), Stage::Has);
                }
                Stage::Has(own) if own.loan.look(waker).is_ready() => {
                    self.stage = Stage::Away(Instant::now() + AWAY);
                }
                Stage::Has(_) => break,
            }
        }
        if let Stage::Has(own) = &mut self.stage { Some(own) } else { None }
    }

    /// Another speed or format. One that the port cannot do changes nothing.
    pub fn change(&mut self, line: Line) {
        self.line = line;
        if let Stage::Has(own) = &mut self.stage
            && let Err(why) = own.port.change(line)
        {
            defmt::warn!("a serial port stays as it is: {}", defmt::Debug2Format(&why));
        }
    }
}

fn tell_lines(own: &mut Own, beside: Beside, told: Option<[Level; 2]>) {
    let (Some(pins), Some(levels)) = (beside.lines, told) else { return };
    if let Err(why) = own.tell(pins, levels) {
        defmt::warn!("RTS and DTR are not driven: {}", why);
    }
}

/// Sends these, which are of the [`Buffers`] of the port. So they stay where they are until it is closed.
fn start_out(which: Which, bytes: &[AtomicU8]) {
    let (channel, port) = (which.channel_out(), which.registers());
    let ch = pac::DMA1.ch(channel);
    ch.cr().write_value(Cr(0));
    pac::DMAMUX1.ccr(channel).write(|w| w.set_dmareq_id(which.requests().1));
    ch.par().write_value(port.tdr().as_ptr() as u32);
    ch.mar().write_value(bytes.as_ptr() as u32);
    ch.ndtr().write(|w| w.set_ndt(bytes.len() as u32));
    // As in `Speaks::say`.
    port.icr().write(|w| w.set_tc(true));
    ch.cr().write(|w| {
        w.set_dir(dma_vals::Dir::FromMemory);
        w.set_minc(true);
        w.set_en(true);
    });
}

pub struct Speaks<'h> {
    which: Which,
    dma: dma::Channel<'static>,
    /// A pin that says who talks, and what it is while we do.
    turns: Option<(Loose<'h>, Level)>,
}

/// The most that one transfer takes.
const MOST: usize = 0xffff;

impl<'h> Speaks<'h> {
    /// For who has just opened the port.
    fn new(which: Which) -> Self {
        // SAFETY: the claim to the port is there once, and its channels belong to nobody else.
        let dma = unsafe {
            match which {
                Which::Usart => dma::Channel::new(DMA1_CH5::steal(), Interrupts),
                Which::Lpuart => dma::Channel::new(DMA1_CH1::steal(), Interrupts),
            }
        };
        Self { which, dma, turns: None }
    }

    /// For a wire on which both sides talk, one after the other (RS-485): the pin is at `level` from before the first bit
    /// to after the last one, and else at the other one.
    pub fn take_turns(&mut self, mut pin: Loose<'h>, level: Level) {
        pin.drive(other(level));
        self.turns = Some((pin, level));
    }

    /// Until the last bit is on the wire, so nothing is cut off by what comes after. Dropped halfway, the rest is not sent.
    pub async fn say(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let state = self.which.state();
        let port = self.which.registers();
        let _back = self.turns.as_mut().map(|(pin, level)| {
            pin.set(*level);
            Back { state, pin: pin.pin(), level: other(*level) }
        });
        for part in bytes.chunks(MOST) {
            // The flag stays from before, and what DMA writes does not clear it. RM0434 asks for this.
            port.icr().write(|w| w.set_tc(true));
            // SAFETY: the port is on for as long as this borrows it, and the bytes stay until the transfer is over or
            // dropped, which stops it.
            unsafe {
                let to = port.tdr().as_ptr().cast::<u8>();
                self.dma.write(self.which.requests().1, part, to, Default::default()).await;
            }
        }
        if let Some(back) = &_back {
            state.after.lock(|after| after.set(Some((back.pin, back.level))));
        }
        poll_fn(|context| {
            state.speaker.register(context.waker());
            if port.isr().read().tc() {
                return Poll::Ready(());
            }
            cortex_m::interrupt::free(|_| port.cr1().modify(|w| w.set_tcie(true)));
            Poll::Pending
        })
        .await;
    }
}

const fn other(level: Level) -> Level {
    match level {
        Level::Low => Level::High,
        Level::High => Level::Low,
    }
}

/// The pin that says who talks goes back, also when what we say is dropped halfway.
struct Back {
    state: &'static State,
    pin: Pin,
    level: Level,
}

impl Drop for Back {
    fn drop(&mut self) {
        self.state.after.lock(|after| after.set(None));
        set(self.pin, self.level);
    }
}
