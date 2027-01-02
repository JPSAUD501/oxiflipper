// SPDX-License-Identifier: GPL-3.0-only

//! The two buses on the header, with us as the one that asks.

use core::{
    future::poll_fn,
    ops::RangeInclusive,
    task::{Context, Poll},
};

use embassy_stm32::{
    bind_interrupts,
    dma::{self, TransferOptions},
    gpio::{AfType, Level, OutputType, Pull, Speed},
    i2c::{Address, Error},
    interrupt::typelevel::{Handler, I2C3_ER, I2C3_EV, Interrupt},
    pac::{
        self,
        i2c::{
            regs::{Cr1, Timingr},
            vals::{Addmode, Autoend, Dir, Reload},
        },
        spi::vals::{self, Ds, Frxth},
    },
    peripherals::{DMA2_CH6, DMA2_CH7, I2C3, SPI1},
    rcc,
    spi::{Mode, Phase, Polarity, RxDma, TxDma},
};
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::{Duration, Instant};
use embedded_hal::i2c::Operation;
use oxiflipper_header::Pin;

use super::{Claim, Header, Loose, Parts, Refusal, Wire, wire};
use crate::{held::Held, interrupts, sleep};

bind_interrupts!(struct Interrupts {
    I2C3_EV => Tells;
    I2C3_ER => Tells;
});

const BUS: pac::i2c::I2c = pac::I2C3;
/// Whoever has the bus.
static WAITS: AtomicWaker = AtomicWaker::new();

/// Something came to its end on the bus. It asks again when it is looked at.
struct Tells;

impl<I: Interrupt> Handler<I> for Tells {
    unsafe fn on_interrupt() {
        BUS.cr1().modify(|w| w.0 &= !ASKS.0);
        WAITS.wake();
    }
}

/// On, and nothing tells when it goes on.
const ON: Cr1 = Cr1(1);
/// All that can tell it: a byte that goes or came, no answer, the stop, the end of a part, and an error.
const ASKS: Cr1 = Cr1(0b1111_0110);

/// I2C, with its data on C1 and its clock on C0, for addresses of 7 bits or of 10.
pub struct Chips<'h> {
    going: Option<Going>,
    /// Clock and data.
    _pins: [Wire; 2],
    _claim: Claim<'h>,
}

/// Where a talk is.
struct Going {
    /// The step, and how many of its bytes went or came.
    step: usize,
    at: usize,
    ends: Instant,
    is_refused: bool,
}

/// Why there is no bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoBus {
    Refused(Refusal),
    /// This wire is low while nobody talks. Nothing is plugged in that pulls it up, or a chip holds it.
    Low(Pin),
}

/// The addresses that a chip can have. The others mean something else.
pub const ADDRESSES: RangeInclusive<u8> = 0x08..=0x77;

impl<'h> Chips<'h> {
    pub const SPEEDS: RangeInclusive<u32> = 10_000..=1_000_000;
    /// Of I2C3, for both pins.
    const FUNCTION: u8 = 4;

    /// The pins pull a little themselves, for a wire that has nothing on it.
    pub fn new(header: &Header<'h>, hertz: u32) -> Result<Self, NoBus> {
        if !Self::SPEEDS.contains(&hertz) {
            return Err(NoBus::Refused(Refusal::Unable));
        }
        let claim = header.claim(Parts::pins([Pin::C0, Pin::C1]).and(Parts::I2C)).map_err(NoBus::Refused)?;
        let mut pins = [Pin::C0, Pin::C1].map(wire);
        let [clock, data] = &mut pins;
        for wire in [&mut *clock, &mut *data] {
            wire.set_high();
            wire.set_as_input_output_pull(Speed::Low, Pull::Up);
        }
        // Longer than the pull needs for a wire of a meter.
        moment();
        if clock.is_low() {
            return Err(NoBus::Low(Pin::C0));
        }
        // A chip that was left in the middle of a byte holds its bit until it hears the rest of the clock.
        for _ in 0..9 {
            if data.is_high() {
                break;
            }
            clock.set_low();
            moment();
            clock.set_high();
            moment();
        }
        if data.is_low() {
            return Err(NoBus::Low(Pin::C1));
        }
        rcc::enable_and_reset::<I2C3>();
        BUS.timingr().write_value(timing(hertz));
        for wire in &mut pins {
            let does = AfType::output_pull(OutputType::OpenDrain, Speed::Medium, Pull::Up);
            wire.set_as_af_unchecked(Self::FUNCTION, does);
        }
        // SAFETY: the handler shares nothing outside of a critical section.
        unsafe {
            I2C3_EV::enable();
            I2C3_ER::enable();
        }
        Ok(Self { going: None, _pins: pins, _claim: claim })
    }

    /// All the steps in one go, with one start before the first and one stop after the last. Two in the same direction are
    /// one longer one, and a chip with ten bits hears its address again before it is read (Read in RM0434). None but the
    /// only one may be empty. It takes `patience` at most, and leaves a bus that can be used again. It is called with the
    /// same things until it is ready.
    pub fn poll_talk(
        &mut self,
        context: &mut Context<'_>,
        address: Address,
        steps: &mut [Operation<'_>],
        patience: Duration,
    ) -> Poll<Result<(), Error>> {
        WAITS.register(context.waker());
        let going = match &mut self.going {
            Some(going) => going,
            none => {
                BUS.cr1().write_value(ON);
                let going = Going { step: 0, at: 0, ends: Instant::now() + patience, is_refused: false };
                going.ask(address, steps, true);
                none.insert(going)
            }
        };
        let ended = loop {
            let now = BUS.isr().read();
            // The chip can say this for nothing, and then the talk goes on (Read in its errata, ES0394, 2.13.2).
            BUS.icr().write(|w| {
                w.set_berrcf(true);
                w.set_nackcf(now.nackf());
            });
            // The stop comes by itself after this.
            going.is_refused |= now.nackf();
            if now.arlo() {
                break Err(Error::Arbitration);
            }
            if now.rxne() || now.txis() {
                going.pass(steps);
            } else if now.tcr() || now.tc() {
                going.ask(address, steps, now.tc());
            } else if now.stopf() {
                break if going.is_refused { Err(Error::Nack) } else { Ok(()) };
            } else if Instant::now() >= going.ends {
                break Err(Error::Timeout);
            } else {
                embassy_time_driver::schedule_wake(going.ends.as_ticks(), context.waker());
                BUS.cr1().write_value(Cr1(ON.0 | ASKS.0));
                return Poll::Pending;
            }
        };
        self.stop();
        Poll::Ready(ended)
    }

    /// Whether somebody began a talk that is not over.
    pub const fn is_talking(&self) -> bool {
        self.going.is_some()
    }

    /// The same for who can wait. Dropped halfway, it ends where it is.
    pub async fn talk(
        &mut self,
        address: Address,
        steps: &mut [Operation<'_>],
        patience: Duration,
    ) -> Result<(), Error> {
        self.stop();
        poll_fn(|context| self.poll_talk(context, address, steps, patience)).await
    }

    /// Off, it lets go of both wires, and forgets all that it was about to do.
    fn stop(&mut self) {
        self.going = None;
        BUS.cr1().write_value(Cr1(0));
        // It takes a few clocks until it is.
        while BUS.cr1().read().pe() {}
    }
}

impl Going {
    /// Asks for the bytes of this direction that are left, or for as many as the part can count. The stop comes by itself
    /// after the last ones.
    fn ask(&self, address: Address, steps: &[Operation<'_>], is_new: bool) {
        // After the last byte of a step it still stands there.
        let steps = steps.get(self.step..).unwrap_or_default();
        let (done, rest) = match steps.split_first() {
            Some((first, rest)) if !rest.is_empty() && length(first) == self.at => (0, rest),
            _ => (self.at, steps),
        };
        let reads = |step: &Operation<'_>| matches!(step, Operation::Read(_));
        let is_read = rest.first().is_some_and(reads);
        let same = rest.iter().take_while(|step| reads(step) == is_read);
        let (count, bytes) = same.fold((0, 0), |(count, bytes), step| (count + 1, bytes + length(step)));
        let left = bytes - done;
        let (address, mode) = match address {
            Address::SevenBit(address) => (u16::from(address) << 1, Addmode::Bit7),
            Address::TenBit(address) => (address, Addmode::Bit10),
        };
        BUS.cr2().write(|w| {
            w.set_sadd(address);
            w.set_add10(mode);
            w.set_dir(if is_read { Dir::Read } else { Dir::Write });
            w.set_nbytes(left.min(255) as u8);
            w.set_reload(if left > 255 { Reload::NotCompleted } else { Reload::Completed });
            w.set_autoend(if count == rest.len() { Autoend::Automatic } else { Autoend::Software });
            w.set_start(is_new);
        });
    }

    /// Gives the next byte, or takes it.
    fn pass(&mut self, steps: &mut [Operation<'_>]) {
        while steps.get(self.step).is_some_and(|step| self.at >= length(step)) {
            (self.step, self.at) = (self.step + 1, 0);
        }
        match steps.get_mut(self.step) {
            Some(Operation::Write(bytes)) => BUS.txdr().write(|w| w.set_txdata(bytes[self.at])),
            Some(Operation::Read(bytes)) => bytes[self.at] = BUS.rxdr().read().rxdata(),
            None => {}
        }
        self.at += 1;
    }
}

const fn length(step: &Operation<'_>) -> usize {
    match step {
        Operation::Read(bytes) => bytes.len(),
        Operation::Write(bytes) => bytes.len(),
    }
}

/// How the part counts this speed from its clock of 64 MHz: how long the clock is low and high, and how long the data is
/// there before and after. The times are those of the specification, by way of Embassy, which counts the same.
fn timing(hertz: u32) -> Timingr {
    const CLOCK: u32 = 64_000_000;
    // The least that divides the clock, how often that fits at most, how many parts a beat has with one of them high, and
    // the two times.
    let (least, most, parts, after, before): (u32, u32, u32, u32, u32) = match hertz {
        ..=100_000 => (5, 512, 2, 32, 128),
        100_001..=400_000 => (2, 384, 3, 16, 32),
        _ => (1, 384, 3, 8, 16),
    };
    let ratio = CLOCK / hertz;
    let first = (ratio - 1) / most + 1;
    let high = (ratio / first - parts) / parts + 1;
    let divided = first.max(least);
    let scaled = |count: u32| ((count * first).div_ceil(divided) - 1) as u8;
    let mut timing = Timingr(0);
    timing.set_presc((divided - 1) as u8);
    timing.set_sclh(scaled(high));
    timing.set_scll(scaled(high * (parts - 1)));
    timing.set_sdadel(after.div_ceil(divided).clamp(2, 15) as u8);
    timing.set_scldel((before / divided - 1).clamp(4, 15) as u8);
    timing
}

/// Half of a slow clock.
fn moment() {
    cortex_m::asm::delay(64 * 10);
}

/// How the words go over the wires to a chip on SPI.
#[derive(Clone, Copy)]
pub struct Format {
    /// The chip gets the next speed below that there is: 32 MHz, or that divided by two until 250 kHz.
    pub hertz: u32,
    pub mode: Mode,
    /// From 4 to 16.
    pub bits: u8,
    pub is_lowest_first: bool,
    /// It is low while it is selected, and most often A4, or C3 for the second one of a board with two. None is that
    /// whoever has the chip does that.
    pub select: Option<Pin>,
}

impl Format {
    /// Bytes with the highest bit first, for a chip on A4.
    pub const fn bytes(hertz: u32, mode: Mode) -> Self {
        Self { hertz, mode, bits: 8, is_lowest_first: false, select: Some(Pin::A4) }
    }

    /// A word of more bits than a byte has takes two, the lower one first.
    pub const fn size(self) -> usize {
        if self.bits > 8 { 2 } else { 1 }
    }

    /// By how often the clock of 64 MHz is halved, without the first time.
    fn halves(self) -> Option<u8> {
        (0..8).find(|halves| 32_000_000 >> halves <= self.hertz)
    }
}

/// SPI, with what goes out on A7, what comes in on A6 and its clock on B3. A transfer goes between [`select`](Self::select)
/// and [`let_go`](Self::let_go). Embassy has no words of four to seven bits that a program can choose while it runs.
pub struct Chip<'h> {
    size: usize,
    select: Option<Loose<'h>>,
    is_selected: bool,
    _pins: [Wire; 3],
    _claim: Claim<'h>,
    _awake: Held,
}

impl<'h> Chip<'h> {
    pub fn new(header: &Header<'h>, format: Format) -> Result<Self, Refusal> {
        let halves = format.halves().filter(|_| (4..=16).contains(&format.bits)).ok_or(Refusal::Unable)?;
        let mut select = format.select.map(|pin| header.pin(pin)).transpose()?;
        if let Some(select) = &mut select {
            select.drive(Level::High);
        }
        let claim = header.claim(Parts::pins([Pin::A7, Pin::A6, Pin::B3]).and(Parts::SPI))?;
        rcc::enable_and_reset::<SPI1>();
        let spi = pac::SPI1;
        spi.cr2().write(|w| {
            w.set_ds(Ds::from_bits(format.bits - 1));
            // With one byte there is something to take.
            w.set_frxth(Frxth::from_bits(u8::from(format.size() == 1)));
            w.set_rxdmaen(true);
            w.set_txdmaen(true);
        });
        spi.cr1().write(|w| {
            w.set_cpha(if format.mode.phase == Phase::CaptureOnFirstTransition {
                vals::Cpha::FirstEdge
            } else {
                vals::Cpha::SecondEdge
            });
            w.set_cpol(if format.mode.polarity == Polarity::IdleLow {
                vals::Cpol::IdleLow
            } else {
                vals::Cpol::IdleHigh
            });
            w.set_lsbfirst(if format.is_lowest_first { vals::Lsbfirst::LsbFirst } else { vals::Lsbfirst::MsbFirst });
            w.set_mstr(vals::Mstr::Master);
            w.set_ssm(true);
            w.set_ssi(true);
            w.set_br(vals::Br::from_bits(halves));
            w.set_spe(true);
        });
        // The clock rests as it should before the pin has it.
        let pins = [Pin::A7, Pin::A6, Pin::B3].map(|pin| {
            let mut wire = wire(pin);
            let does = if pin == Pin::A6 {
                AfType::input(Pull::None)
            } else {
                AfType::output(OutputType::PushPull, Speed::VeryHigh)
            };
            wire.set_as_af_unchecked(SPI_1, does);
            wire
        });
        let size = format.size();
        Ok(Self { size, select, is_selected: false, _pins: pins, _claim: claim, _awake: sleep::stay_awake() })
    }

    pub fn select(&mut self) {
        self.is_selected = true;
        if let Some(select) = &mut self.select {
            select.set(Level::Low);
        }
    }

    pub fn let_go(&mut self) {
        self.is_selected = false;
        if let Some(select) = &mut self.select {
            select.set(Level::High);
        }
    }

    pub const fn is_selected(&self) -> bool {
        self.is_selected
    }

    /// Sends the first bytes, and has what came back meanwhile in their place. Words of two bytes have to be whole.
    /// Dropped halfway, the rest is not sent.
    pub async fn swap(&mut self, words: &mut Words, bytes: usize) -> Result<(), Refusal> {
        let count = bytes / self.size;
        if bytes > words.0.len() || !bytes.is_multiple_of(self.size) {
            return Err(Refusal::Unable);
        }
        if count == 0 {
            return Ok(());
        }
        let start = words.0.as_mut_ptr();
        if self.size == 1 {
            // SAFETY: so many bytes are there.
            unsafe { go(start, count).await };
        } else {
            // SAFETY: so many words are there, and they begin where one can.
            unsafe { go(start.cast::<u16>(), count).await };
        }
        Ok(())
    }
}

/// What a transfer sends and gets, where DMA takes words of two bytes as well.
#[repr(align(4))]
pub struct Words(pub [u8; Self::MOST]);

impl Words {
    pub const MOST: usize = 512;

    pub const fn new() -> Self {
        Self([0; Self::MOST])
    }
}

/// What the pins call the port.
const SPI_1: u8 = 5;

/// DMA reads each word before it writes what came for it, because nothing comes before something went out.
///
/// # Safety
///
/// Whoever calls it has the port and its two channels, and `count` words begin at `words`.
async unsafe fn go<W: dma::word::Word>(words: *mut W, count: usize) {
    let port = pac::SPI1.dr16().as_ptr();
    let all = core::ptr::slice_from_raw_parts_mut(words, count);
    // SAFETY: the claim to the port is there once, and the channels go with it.
    let (into, out) = unsafe { (DMA2_CH6::steal(), DMA2_CH7::steal()) };
    let requests = (RxDma::<SPI1>::request(&*into), TxDma::<SPI1>::request(&*out));
    let mut into = dma::Channel::new(into, interrupts::Interrupts);
    let mut out = dma::Channel::new(out, interrupts::Interrupts);
    let mut first = TransferOptions::default();
    first.priority = dma::Priority::High;
    // SAFETY: the words stay until both are over, or dropped, which stops them.
    unsafe {
        let comes = into.read_raw(requests.0, port.cast::<W>(), all, first);
        let _goes = out.write_raw(requests.1, all.cast_const(), port.cast::<W>(), TransferOptions::default());
        comes.await;
    }
}

impl Drop for Chip<'_> {
    fn drop(&mut self) {
        // Before the clock of the port, and before its pins let go.
        self.let_go();
        rcc::disable::<SPI1>();
    }
}
