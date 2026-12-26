// SPDX-License-Identifier: GPL-3.0-only

//! The two buses on the header, with us as the one that asks.

use core::ops::RangeInclusive;

use embassy_stm32::{
    bind_interrupts,
    dma::{self, TransferOptions},
    gpio::{AfType, Level, OutputType, Pull, Speed},
    i2c::{self, Address, Error, I2c, Master},
    mode::Async,
    pac::{
        self,
        spi::vals::{self, Ds, Frxth},
    },
    peripherals::{DMA2_CH6, DMA2_CH7, I2C3, PC0, PC1, SPI1},
    rcc,
    spi::{Mode, Phase, Polarity, RxDma, TxDma},
    time::Hertz,
};
use embassy_time::{Duration, with_timeout};
use embedded_hal::i2c::Operation;
use oxiflipper_header::Pin;

use super::{Claim, Header, Loose, Parts, Refusal, Wire, wire};
use crate::{held::Held, interrupts, sleep};

bind_interrupts!(struct Interrupts {
    I2C3_EV => i2c::EventInterruptHandler<I2C3>;
    I2C3_ER => i2c::ErrorInterruptHandler<I2C3>;
});

/// I2C, with its data on C1 and its clock on C0. A transfer goes through `bus`, with addresses of 7 bits or of 10.
pub struct Chips<'h> {
    pub bus: I2c<'static, Async, Master>,
    /// Embassy leaves their pulls.
    _pins: [Wire; 2],
    _claim: Claim<'h>,
}

/// Why there is no bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoBus {
    Refused(Refusal),
    /// This wire is low while nobody talks. Nothing is plugged in that pulls it up, or a chip holds it.
    Low(Pin),
}

/// What a scan heard: bit 8 is for the address 8, and so on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub chips: u128,
    /// Neither a yes nor a no, such as from a chip that held the clock for too long.
    pub unclear: u128,
}

/// The addresses that a chip can have. The others mean something else.
const ADDRESSES: RangeInclusive<u8> = 0x08..=0x77;

impl<'h> Chips<'h> {
    pub const SPEEDS: RangeInclusive<u32> = 10_000..=1_000_000;

    /// A chip has `patience` for each transfer. The pins pull a little themselves, for a wire that has nothing on it.
    pub fn new(header: &Header<'h>, hertz: u32, patience: Duration) -> Result<Self, NoBus> {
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
        let mut config = i2c::Config::default();
        config.frequency = Hertz(hertz);
        config.timeout = patience;
        config.scl_pullup = true;
        config.sda_pullup = true;
        // SAFETY: the claim to all of them is there once.
        let bus = unsafe { I2c::new_no_dma(I2C3::steal(), PC0::steal(), PC1::steal(), Interrupts, config) };
        Ok(Self { bus, _pins: pins, _claim: claim })
    }

    /// All the steps in one go, with one start before the first and one stop after the last. Two in the same direction are
    /// one longer one, and a chip with ten bits hears its address again before it is read (Read in RM0434). It takes
    /// `patience` at most, and leaves a bus that can be used again.
    pub async fn talk(
        &mut self,
        address: Address,
        steps: &mut [Operation<'_>],
        patience: Duration,
    ) -> Result<(), Error> {
        let done = with_timeout(patience, self.bus.transaction(address, steps)).await;
        done.unwrap_or_else(|_| {
            self.bus.soft_reset();
            Err(Error::Timeout)
        })
    }

    /// Whether a chip says that this is its address. It is asked to take nothing.
    pub async fn is_there(&mut self, address: u8) -> Result<bool, Error> {
        match self.bus.write(Address::SevenBit(address), &[]).await {
            Ok(()) => Ok(true),
            Err(Error::Nack) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Asks every address, whatever one of them does.
    pub async fn scan(&mut self) -> Found {
        let mut found = Found::default();
        for address in ADDRESSES {
            match self.is_there(address).await {
                Ok(true) => found.chips |= 1 << address,
                Ok(false) => {}
                Err(_) => found.unclear |= 1 << address,
            }
        }
        found
    }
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
