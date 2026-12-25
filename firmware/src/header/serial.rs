// SPDX-License-Identifier: GPL-3.0-only

//! The two serial ports, both ways at once. What comes in goes round a ring by DMA whether somebody reads or not, and
//! [`Ear`] knows what was lost. Embassy's own driver stops at the first byte with noise, and throws away what came before.

use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    sync::atomic::{AtomicU8, Ordering::Relaxed},
    task::Poll,
};

use embassy_futures::select::select;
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
use embassy_time::Timer;
use oxiflipper_header::{Ear, Heard, Line, Pin, Registers, Unfit, Wrong};

use super::{Claim, Header, Loose, Parts, Refusal, Wire, set, wire};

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

/// Which of its two wires are the port's. The other pin stays free.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ways {
    Both,
    Speaks,
    Hears,
}

/// At 115200 baud it is full after 89 ms, and at 4 Mbaud after 2.5 ms.
const RING: usize = 1024;

struct State {
    ear: CriticalSectionMutex<RefCell<Ear<RING>>>,
    reader: AtomicWaker,
    speaker: AtomicWaker,
    /// What changes as soon as the last byte is out.
    after: CriticalSectionMutex<Cell<Option<(Pin, Level)>>>,
}

impl State {
    const fn new() -> Self {
        Self {
            ear: CriticalSectionMutex::new(RefCell::new(Ear::new())),
            reader: AtomicWaker::new(),
            speaker: AtomicWaker::new(),
            after: CriticalSectionMutex::new(Cell::new(None)),
        }
    }
}

static STATES: [State; 2] = [State::new(), State::new()];
/// Apart from the rest, so that all of it starts as zero and takes no flash.
static RINGS: [[AtomicU8; RING]; 2] = [const { [const { AtomicU8::new(0) }; RING] }; 2];

impl Which {
    pub const ALL: [Self; 2] = [Self::Usart, Self::Lpuart];

    fn state(self) -> &'static State {
        &STATES[self as usize]
    }

    fn ring(self) -> &'static [AtomicU8; RING] {
        &RINGS[self as usize]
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
            // The port says so of the byte that it has, before DMA puts it into the ring or right after.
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
}

impl From<Refusal> for Closed {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

/// A serial port that is open. Its two halves work at once.
pub struct Port<'h> {
    pub hears: Hears,
    pub speaks: Speaks<'h>,
    which: Which,
    line: Registers,
    _pins: [Option<Wire>; 2],
    _claim: Claim<'h>,
}

impl<'h> Port<'h> {
    pub fn open(header: &'h Header<'_>, which: Which, line: Line, ways: Ways) -> Result<Self, Closed> {
        let (tx, rx) = which.pins();
        let part = if which == Which::Usart { Parts::USART } else { Parts::LPUART };
        let registers = which.fit(line).map_err(Closed::Unfit)?;
        let does = |way| ways == Ways::Both || ways == way;
        let pins = [(Ways::Speaks, tx), (Ways::Hears, rx)].map(|(way, pin)| does(way).then_some(pin));
        let claim = header.claim(pins.into_iter().flatten().fold(part, |parts, pin| parts.and(Parts::pin(pin))))?;

        match which {
            Which::Usart => rcc::enable_and_reset::<USART1>(),
            Which::Lpuart => rcc::enable_and_reset::<LPUART1>(),
        }
        which.state().after.lock(|after| after.set(None));
        let port = which.registers();
        set_line(port, which, &registers);
        port.cr3().write(|w| {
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
        if does(Ways::Hears) {
            start_ring(which);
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
        // SAFETY: the claim to the port is there once, and its channels belong to nobody else.
        let dma = unsafe {
            match which {
                Which::Usart => dma::Channel::new(DMA1_CH5::steal(), Interrupts),
                Which::Lpuart => dma::Channel::new(DMA1_CH1::steal(), Interrupts),
            }
        };
        Ok(Self {
            hears: Hears { which, mask: registers.mask },
            speaks: Speaks { which, dma, turns: None },
            which,
            line: registers,
            _pins: [out, into],
            _claim: claim,
        })
    }

    /// Another speed or format, once all that was sent is out. What is just coming in is lost.
    pub fn change(&mut self, line: Line) -> Result<(), Unfit> {
        let registers = self.which.fit(line)?;
        let port = self.which.registers();
        port.cr1().modify(|w| w.set_ue(false));
        set_line(port, self.which, &registers);
        port.cr1().modify(|w| w.set_ue(true));
        self.hears.mask = registers.mask;
        self.line = registers;
        Ok(())
    }

    /// The speed that it really has, in baud.
    pub const fn speed(&self) -> u32 {
        self.line.speed
    }
}

impl Drop for Port<'_> {
    fn drop(&mut self) {
        // The pins are analog right after this, because they are dropped with it.
        self.which.registers().cr1().write(|_| {});
        pac::DMA1.ch(self.which.channel()).cr().write_value(Cr(0));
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
fn set_line(port: Usart, which: Which, line: &Registers) {
    port.presc().write(|w| w.set_prescaler(vals::Presc::from_bits(line.prescaler)));
    match which {
        Which::Usart => port.brr().write(|w| w.0 = line.divider),
        Which::Lpuart => pac::LPUART1.brr().write(|w| w.0 = line.divider),
    }
    port.cr2().write(|w| w.set_stop(vals::Stop::from_bits(line.stop)));
    port.cr1().modify(|w| {
        w.set_m0(vals::M0::from_bits(line.length & 1));
        w.set_m1(vals::M1::from_bits(line.length >> 1));
        w.set_pce(line.parity != oxiflipper_header::Parity::None);
        w.set_ps(if line.parity == oxiflipper_header::Parity::Odd { vals::Ps::Odd } else { vals::Ps::Even });
    });
}

fn start_ring(which: Which) {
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
    ch.mar().write_value(which.ring().as_ptr() as u32);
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
    /// The next byte is not what was sent, or some are missing before it.
    Wrong(Wrong),
    /// The line rests after the last byte.
    Quiet,
}

pub struct Hears {
    which: Which,
    mask: u8,
}

/// How long to gather bytes after the first one, so that not each of them wakes somebody. The line says when it rests, so
/// only one that goes on and on waits this long.
const GATHER: u64 = 4;

impl Hears {
    /// Waits for the next thing, whatever that is. Nothing is lost when this is dropped.
    pub async fn hear(&mut self, buffer: &mut [u8]) -> Came {
        loop {
            if let Some(came) = self.look(buffer) {
                return came;
            }
            self.any(true).await;
            select(self.any(false), Timer::after_millis(GATHER)).await;
        }
    }

    /// What there is now, without waiting.
    pub fn look(&mut self, buffer: &mut [u8]) -> Option<Came> {
        Some(match self.which.with_ear(Ear::next)? {
            Heard::Bytes(range) => {
                let bytes = self.which.ring()[range].iter().zip(buffer);
                let count = bytes.map(|(from, to)| *to = from.load(Relaxed) & self.mask).count();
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

    /// Until an interrupt of the port. A single byte only makes one when `each` is set.
    async fn any(&mut self, each: bool) {
        let state = self.which.state();
        let mut is_first = true;
        poll_fn(|context| {
            state.reader.register(context.waker());
            if !core::mem::take(&mut is_first) {
                return Poll::Ready(());
            }
            if each {
                cortex_m::interrupt::free(|_| self.which.registers().cr1().modify(|w| w.set_rxneie(true)));
                // One that came before that makes no interrupt any more.
                if self.which.with_ear(|ear, left| ear.has_more(left)) {
                    return Poll::Ready(());
                }
            } else if self.which.with_ear(|ear, _| ear.rests()) {
                // A fast line is quiet again before anybody woke.
                return Poll::Ready(());
            }
            Poll::Pending
        })
        .await;
    }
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
