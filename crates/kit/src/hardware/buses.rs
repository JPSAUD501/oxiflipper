// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Level;

use crate::{Pin, Refusal, Which, WireChip, WireTalk, ibutton::Speed};

/// Chips on the pins [`C1`](Pin::C1), for data, and [`C0`](Pin::C0), for the clock.
pub trait I2c {
    /// Up to so many Hz, from 10,000 to 1,000,000. The device only pulls these pins low, and they are high by themselves,
    /// so it [`Listens`](crate::Nature::Listens) and an app may do it as it opens. What erases or writes a memory still
    /// belongs to a key that says so.
    fn open(&mut self, speed: u32) -> Result<(), Refusal>;

    /// Writes to the chip with this address, and then reads from it, in one go. Either may be nothing: with both, it only
    /// finds out whether the chip is there. The address has 7 bits. No answer is
    /// [`Missing::Chip`](crate::Missing::Chip), and a bus that something holds low is
    /// [`Refusal::Damaged`](crate::Refusal::Damaged). At most [`ON_BUS`] bytes go each way.
    fn exchange(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Refusal>;

    /// The same for a chip whose address has 10 bits, or that wants more than one write and one read: from 1 to
    /// [`I2C_STEPS`] steps, and at most [`ON_BUS`] bytes each way in all of them. There is one start before the first and
    /// one stop after the last. Between a write and a read there is only a new start, and two in the same direction are one
    /// longer one.
    fn steps(&mut self, address: I2cAddress, steps: &mut [I2cStep<'_>]) -> Result<(), Refusal>;

    /// Only hears what others say on these pins, as [`News::OnBus`](crate::News::OnBus), and says nothing. It
    /// [`Listens`](crate::Nature::Listens), and takes the place of [`open`](Self::open). What came too fast is a
    /// [`News::Broken`](crate::News::Broken).
    fn overhear(&mut self) -> Result<(), Refusal>;
}

/// The most bytes that one call writes on [`I2c`] or [`OneWire`], and the most that it reads.
pub const ON_BUS: usize = 512;
/// The most steps of one [`I2c::steps`].
pub const I2C_STEPS: usize = 8;

/// How a chip on I2C is called.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum I2cAddress {
    /// 7 bits, as nearly all of them.
    Short(u8),
    /// 10 bits.
    Long(u16),
}

impl I2cAddress {
    /// Whether it has no more bits than it says.
    pub const fn is_possible(self) -> bool {
        match self {
            Self::Short(address) => address < 1 << 7,
            Self::Long(address) => address < 1 << 10,
        }
    }
}

#[derive(PartialEq, Eq, Debug)]
pub enum I2cStep<'a> {
    Write(&'a [u8]),
    Read(&'a mut [u8]),
}

/// What is heard on a bus of I2C.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnBus {
    /// Someone begins, also without a stop before it.
    Start,
    /// The first one after a start is the address, in the upper 7 bits, and whether it reads, in the lowest.
    Byte {
        byte: u8,
        /// Whether the other side said that it has it.
        is_taken: bool,
    },
    Stop,
}

/// Chips on [`A7`](Pin::A7), which is data to the chip, [`A6`](Pin::A6), which is data from it, and [`B3`](Pin::B3), which
/// is the clock.
pub trait Spi {
    /// It [`Serves`](crate::Nature::Serves).
    fn open(&mut self, settings: SpiSettings) -> Result<(), Refusal>;

    /// Chooses the chip, writes, and then reads. Between two calls the chip is not chosen.
    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal>;

    /// Chooses the chip and writes all of it, and what comes back meanwhile takes its place.
    fn transfer(&mut self, bytes: &mut [u8]) -> Result<(), Refusal>;

    /// The device is the chip: something else has the clock, and chooses it with the pin for that. What it says on
    /// [`A7`](Pin::A7) is a [`News::Bytes`](crate::News::Bytes) of channel 0. The device drives only [`A6`](Pin::A6), with
    /// what [`reply`](Self::reply) gave, and with zeros when there is nothing. It [`Serves`](crate::Nature::Serves), and
    /// takes the place of [`open`](Self::open).
    fn follow(&mut self, settings: SpiSettings) -> Result<(), Refusal>;

    /// Goes out as the other side gives the clock, after what is still waiting. It says how much of it there was room for.
    fn reply(&mut self, bytes: &[u8]) -> Result<usize, Refusal>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SpiSettings {
    /// Up to so many Hz.
    pub speed: u32,
    pub mode: SpiMode,
    pub is_lowest_first: bool,
    /// How many bits a word has, from 4 to 16. One of more than 8 takes two bytes, the lower one first.
    pub bits: u8,
    /// The pin that is low while the chip is meant, which is [`A4`](Pin::A4) on most boards. None is that the chip has none,
    /// or that the app drives it itself, because it has to stay low through several calls.
    pub select: Option<Pin>,
}

impl SpiSettings {
    /// Bytes with the highest bit first, for a chip that is chosen with [`A4`](Pin::A4).
    pub const fn new(speed: u32, mode: SpiMode) -> Self {
        Self { speed, mode, is_lowest_first: false, bits: 8, select: Some(Pin::A4) }
    }
}

/// How the clock rests, and with which of its edges a bit counts, as data sheets have it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum SpiMode {
    /// Low, and the first edge.
    #[default]
    Mode0,
    /// Low, and the second.
    Mode1,
    /// High, and the first.
    Mode2,
    /// High, and the second.
    Mode3,
}

/// The two serial ports on the pins. What comes is a [`News::Bytes`](crate::News::Bytes), as soon as it is there, with
/// [`SerialPort::channel`].
pub trait Serial {
    /// Only hears the other side, and does not drive a pin, so it [`Listens`](crate::Nature::Listens): it is for a
    /// receiver of GPS.
    fn listen(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal>;

    /// Hears and talks. It [`Serves`](crate::Nature::Serves).
    fn open(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal>;

    /// Only talks, and the pin that it would hear with stays free. It [`Serves`](crate::Nature::Serves).
    fn talk(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal>;

    /// Says how much of it there was room for. When the last bit of all that was written is out it is a
    /// [`News::Sent`](crate::News::Sent), and then there is room for the rest.
    fn write(&mut self, port: SerialPort, bytes: &[u8]) -> Result<usize, Refusal>;

    /// Closes one of the two.
    fn close(&mut self, port: SerialPort);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SerialPort {
    /// [`Tx`](Pin::Tx) and [`Rx`](Pin::Rx), pins 13 and 14.
    Main,
    /// [`C1`](Pin::C1) sends and [`C0`](Pin::C0) hears, pins 15 and 16.
    Second,
}

impl SerialPort {
    /// As [`News`](crate::News) has it.
    pub const fn channel(self) -> u8 {
        match self {
            Self::Main => 0,
            Self::Second => 1,
        }
    }

    /// The one that the device sends with, and the one that it hears with. With [`SerialSettings::is_swapped`] it is the
    /// other way round.
    pub const fn pins(self) -> [Pin; 2] {
        match self {
            Self::Main => [Pin::Tx, Pin::Rx],
            Self::Second => [Pin::C1, Pin::C0],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SerialSettings {
    /// Any rate from 100 to 4,000,000.
    pub baud: u32,
    pub data: DataBits,
    pub parity: Parity,
    pub stops: Stops,
    /// Whether the two pins change places, for wires that are the wrong way round.
    pub is_swapped: bool,
    /// A pin that is at this level while the port talks, and at the other one while it hears, for the chip of a line where
    /// only one talks at a time (RS-485). The device changes it with the first and the last bit, as no app could.
    pub turns: Option<(Pin, Level)>,
}

impl SerialSettings {
    /// Eight bits, no parity and one stop, as nearly everything talks.
    pub const fn new(baud: u32) -> Self {
        Self { baud, data: DataBits::Eight, parity: Parity::None, stops: Stops::One, is_swapped: false, turns: None }
    }

    /// Whether this port can talk like this. The bits and the one of the parity are 7 to 9 together, and only
    /// [`SerialPort::Main`] has halves of a stop.
    pub const fn is_possible(&self, port: SerialPort) -> bool {
        let bits = self.data.count() + !matches!(self.parity, Parity::None) as u8;
        let has_half = matches!(self.stops, Stops::Half | Stops::OneAndHalf);
        let is_rate = 100 <= self.baud && self.baud <= 4_000_000;
        is_rate && 7 <= bits && bits <= 9 && (matches!(port, SerialPort::Main) || !has_half)
    }
}

/// How many bits a byte has on the line. The upper ones of a byte that are not there are zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DataBits {
    Six,
    Seven,
    Eight,
    /// The ninth goes out as zero and is not heard.
    Nine,
}

impl DataBits {
    pub const fn count(self) -> u8 {
        match self {
            Self::Six => 6,
            Self::Seven => 7,
            Self::Eight => 8,
            Self::Nine => 9,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parity {
    None,
    Even,
    Odd,
}

/// How long the line rests after each byte, in bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stops {
    Half,
    One,
    OneAndHalf,
    Two,
}

/// What is wrong with a byte that came on a serial port. Most often the two sides do not talk alike.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flaw {
    /// Its bits do not go with the one of the parity.
    Parity,
    /// It did not end where it should. The rate or the number of bits is another one, or the line was held low.
    Frame,
    /// The line changed within a bit.
    Noise,
}

/// Chips on one wire, on any pin.
pub trait OneWire {
    /// The device only pulls the wire low, and it is high by itself, so it [`Listens`](crate::Nature::Listens).
    fn open(&mut self, pin: Pin) -> Result<(), Refusal>;

    /// Resets the wire, writes, and then reads. When no chip says that it is there it is
    /// [`Missing::Chip`](crate::Missing::Chip). At most [`ON_BUS`] bytes go each way.
    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal>;

    /// The number of the chip that comes after this one, or of the first one. None is that there are no more.
    fn next(&mut self, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal>;

    /// The same as [`exchange`](Self::exchange), at another speed, without a reset, or with a pause. One without a reset is
    /// never [`Missing::Chip`](crate::Missing::Chip), because nobody says that they are there.
    fn talk(&mut self, how: WireTalk, write: &[u8], read: &mut [u8]) -> Result<(), Refusal>;

    /// One bit. To read one is to write a one and to look whether a chip pulled the wire meanwhile, so it gives what was on
    /// the wire: after a zero that is always a zero.
    fn bit(&mut self, bit: bool, speed: Speed) -> Result<bool, Refusal>;

    /// The same as [`next`](Self::next), among some of the chips. When there are chips and none of these, it is None.
    fn next_of(&mut self, which: Which, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal>;

    /// The device is a chip on this wire. It answers a reset, says its number, is found in a search, and goes to overdrive
    /// when it knows that, all by itself. Each command that a master gives it is a [`News::Told`](crate::News::Told). It
    /// [`Serves`](crate::Nature::Serves), and takes the place of [`open`](Self::open). A chip that does not fit is
    /// [`Refusal::NotPossible`].
    fn be(&mut self, pin: Pin, chip: WireChip<'_>) -> Result<(), Refusal>;

    /// Changes what the chip that the device is says to this command, from the next time on. It takes no key. More bytes
    /// than it said at first are [`Refusal::NotPossible`].
    fn answer(&mut self, code: u8, says: &[u8]) -> Result<(), Refusal>;
}

/// The 5 V on pin 1.
pub trait Power {
    /// It is one of the [`Powers`](crate::Nature::Powers). When too much hangs on it the device turns it off, and it ends
    /// with [`Refusal::Overloaded`](crate::Refusal::Overloaded). When the app is done, the pin is as the person had it.
    fn turn_on(&mut self) -> Result<(), Refusal>;

    /// Turns it off for so many milliseconds and then on again, for a board that has to begin anew. It takes a key, or
    /// that the app turned it on before.
    fn restart(&mut self, off: u32) -> Result<(), Refusal>;

    /// Whether there are 5 V on the pin, whoever turned them on. A cable gives them too. Then an app has nothing to ask for.
    fn is_on(&mut self) -> bool;
}
