// SPDX-License-Identifier: GPL-3.0-only

//! The pins on top and the buses on them, as they cross.

#[cfg(test)]
mod tests;

use oxiflipper_kit::{
    BitShape, DataBits, Drive, Ending, Flaw, I2C_STEPS, I2cAddress, Lasts, News, OnBus, Parity, Part, Pin, Pull,
    Refusal, SerialPort, SerialSettings, Shift, SpiMode, SpiSettings, Stops,
    signal::{Level, Pulse},
};

use crate::{
    hardware::{Item, Row},
    wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole},
};

/// What an app asks of the pins, the buses and the 5 V: each is a call of [`Pins`](oxiflipper_kit::Pins),
/// [`I2c`](oxiflipper_kit::I2c), [`Spi`](oxiflipper_kit::Spi), [`Serial`](oxiflipper_kit::Serial),
/// [`OneWire`](oxiflipper_kit::OneWire) or [`Power`](oxiflipper_kit::Power). The answer has nothing more where nothing is
/// said here.
///
/// It goes right after a [`Request::Wired`](crate::Request::Wired).
///
/// What is longer than [`ROW`](crate::ROW) comes in pieces, and all but the last have `goes_on`. One that is about
/// something else, or that never comes, ends what the pieces before it began.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wired<'a> {
    Watch {
        pin: Pin,
        pull: Pull,
    },
    Listen {
        pin: Pin,
        pull: Pull,
        silence: u32,
    },
    Ask {
        pin: Pin,
        low: u32,
        silence: u32,
    },
    /// The answer has a [`Level`].
    Level(Pin),
    /// The answer has a `u16`.
    Millivolts(Pin),
    Sample {
        pins: Row<'a, Pin>,
        rate: u32,
    },
    Drive {
        pin: Pin,
        how: Drive,
        level: Level,
    },
    Set(Pin, Level),
    Oppose(Pin, Pin),
    /// The pin begins with the last piece, because there can be no pause between two of them.
    Pulses {
        pin: Pin,
        pulses: Row<'a, Pulse>,
        lasts: Lasts,
        goes_on: bool,
    },
    /// The same.
    Bits {
        pin: Pin,
        shape: BitShape,
        bytes: &'a [u8],
        goes_on: bool,
    },
    /// The answer has the frequency, as a `u32`.
    Wave {
        pin: Pin,
        frequency: u32,
        duty: u32,
    },
    Sound(Pin),
    /// The answer has a `u32` for each step that reads.
    Shift {
        clock: Pin,
        speed: u32,
        steps: Row<'a, Shift>,
    },
    Release(Pin),
    OpenI2c {
        speed: u32,
    },
    /// The answer has the bytes of all steps that read, one after the other.
    I2c {
        address: I2cAddress,
        steps: Steps<'a>,
    },
    Overhear,
    OpenSpi(SpiSettings),
    /// Writes, and then reads so many bytes, which the answer has. While it goes on the chip stays chosen.
    Spi {
        write: &'a [u8],
        read: u16,
        goes_on: bool,
    },
    /// The answer has as many bytes. While it goes on the chip stays chosen.
    Transfer {
        bytes: &'a [u8],
        goes_on: bool,
    },
    Follow(SpiSettings),
    /// The answer has how many of the bytes there was room for, as a `u16`.
    Reply(&'a [u8]),
    OpenSerial(SerialPort, Ways, SerialSettings),
    /// The answer has how many of the bytes there was room for, as a `u16`.
    Write(SerialPort, &'a [u8]),
    Close(SerialPort),
    OpenOneWire(Pin),
    /// The answer has the bytes that were read.
    OneWire {
        write: &'a [u8],
        read: u16,
    },
    /// The answer has the number of a chip, or none.
    Next(Option<[u8; 8]>),
    PowerOn,
    RestartPower {
        off: u32,
    },
    /// The answer has a `bool`.
    IsPowerOn,
}

/// What a serial port is open for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ways {
    Hears,
    Talks,
    Both,
}

/// The steps on I2C, without the room for what is read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Steps<'a> {
    all: [I2cAsk<'a>; I2C_STEPS],
    count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum I2cAsk<'a> {
    Write(&'a [u8]),
    /// So many bytes.
    Read(u16),
}

impl<'a> Steps<'a> {
    /// None is that there are more than [`I2C_STEPS`].
    pub fn new(steps: impl Iterator<Item = I2cAsk<'a>>) -> Option<Self> {
        let (mut all, mut count) = ([I2cAsk::Read(0); I2C_STEPS], 0);
        for step in steps {
            *all.get_mut(count)? = step;
            count += 1;
        }
        Some(Self { all, count })
    }

    pub fn as_slice(&self) -> &[I2cAsk<'a>] {
        &self.all[..self.count]
    }
}

impl<'a> Crosses<'a> for Steps<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.many(self.as_slice(), I2C_STEPS);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut all = [I2cAsk::Read(0); I2C_STEPS];
        let count = from.many(&mut all)?.len();
        Ok(Self { all, count })
    }
}

/// What comes of the pins and the buses, as [`News`] has it. It goes right after an [`Event::Told`](crate::Event::Told).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Told<'a> {
    Ended(Part, Ending),
    Lost(Part, Refusal),
    Broken(Part, u8),
    /// At most [`ROW`](crate::ROW) of them.
    Bytes(Part, u8, &'a [u8]),
    Pause(u8),
    Pin(Pin, Level, u32),
    PinPulses(Pin, Row<'a, Pulse>),
    PinSilence(Pin),
    PulsesOver(Pin),
    Samples(Row<'a, u16>),
    OnBus(Row<'a, OnBus>),
    Sent(Part, u8),
    Flawed(u8, Flaw),
}

impl<'a> Told<'a> {
    /// None is that it is not from the pins, or longer than one row.
    pub fn of(news: News<'a>) -> Option<Self> {
        Some(match news {
            News::Ended(part, ending) => Self::Ended(part, ending),
            News::Lost(part, refusal) => Self::Lost(part, refusal),
            News::Broken(part, channel) => Self::Broken(part, channel),
            News::Bytes(part, channel, bytes) if bytes.len() <= crate::ROW => Self::Bytes(part, channel, bytes),
            News::Pause(channel) => Self::Pause(channel),
            News::Pin(pin, level, at) => Self::Pin(pin, level, at),
            News::PinPulses(pin, pulses) => Self::PinPulses(pin, Row::new(pulses)?),
            News::PinSilence(pin) => Self::PinSilence(pin),
            News::PulsesOver(pin) => Self::PulsesOver(pin),
            News::Samples(samples) => Self::Samples(Row::new(samples)?),
            News::OnBus(heard) => Self::OnBus(Row::new(heard)?),
            News::Sent(part, channel) => Self::Sent(part, channel),
            News::Flawed(channel, flaw) => Self::Flawed(channel, flaw),
            _ => return None,
        })
    }

    /// Gives it as an app hears it.
    #[inline(never)]
    pub(crate) fn tell<T>(self, hear: impl FnOnce(News<'_>) -> T) -> T {
        match self {
            Self::Ended(part, ending) => hear(News::Ended(part, ending)),
            Self::Lost(part, refusal) => hear(News::Lost(part, refusal)),
            Self::Broken(part, channel) => hear(News::Broken(part, channel)),
            Self::Bytes(part, channel, bytes) => hear(News::Bytes(part, channel, bytes)),
            Self::Pause(channel) => hear(News::Pause(channel)),
            Self::Pin(pin, level, at) => hear(News::Pin(pin, level, at)),
            Self::PinPulses(pin, pulses) => {
                hear(News::PinPulses(pin, pulses.copy_to(&mut [Pulse::low(0); Pulse::MOST])))
            }
            Self::PinSilence(pin) => hear(News::PinSilence(pin)),
            Self::PulsesOver(pin) => hear(News::PulsesOver(pin)),
            Self::Samples(samples) => hear(News::Samples(samples.copy_to(&mut [0; u16::MOST]))),
            Self::OnBus(heard) => hear(News::OnBus(heard.copy_to(&mut [OnBus::Start; OnBus::MOST]))),
            Self::Sent(part, channel) => hear(News::Sent(part, channel)),
            Self::Flawed(channel, flaw) => hear(News::Flawed(channel, flaw)),
        }
    }
}

crosses_as!(Wired<'a> {
    0 => Watch { pin, pull },
    1 => Listen { pin, pull, silence },
    2 => Ask { pin, low, silence },
    3 => Level(pin),
    4 => Millivolts(pin),
    5 => Sample { pins, rate },
    6 => Drive { pin, how, level },
    7 => Set(pin, level),
    8 => Oppose(pin, other),
    9 => Pulses { pin, pulses, lasts, goes_on },
    10 => Bits { pin, shape, bytes, goes_on },
    11 => Wave { pin, frequency, duty },
    12 => Sound(pin),
    13 => Shift { clock, speed, steps },
    14 => Release(pin),
    15 => OpenI2c { speed },
    16 => I2c { address, steps },
    17 => Overhear,
    18 => OpenSpi(settings),
    19 => Spi { write, read, goes_on },
    20 => Transfer { bytes, goes_on },
    21 => Follow(settings),
    22 => Reply(bytes),
    23 => OpenSerial(port, ways, settings),
    24 => Write(port, bytes),
    25 => Close(port),
    26 => OpenOneWire(pin),
    27 => OneWire { write, read },
    28 => Next(after),
    29 => PowerOn,
    30 => RestartPower { off },
    31 => IsPowerOn,
});

crosses_as!(Told<'a> {
    0 => Ended(part, ending),
    1 => Lost(part, refusal),
    2 => Broken(part, channel),
    3 => Bytes(part, channel, bytes),
    4 => Pause(channel),
    5 => Pin(pin, level, at),
    6 => PinPulses(pin, pulses),
    7 => PinSilence(pin),
    8 => PulsesOver(pin),
    9 => Samples(samples),
    10 => OnBus(heard),
    11 => Sent(part, channel),
    12 => Flawed(channel, flaw),
});

impl Crosses<'_> for Pin {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.number());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let number = from.take::<u8>()?;
        Self::ALL.into_iter().find(|pin| pin.number() == number).ok_or(Bad)
    }
}

impl Item for Pin {
    const SIZE: usize = 1;
}

crosses_as!(Pull { 0 => None, 1 => Up, 2 => Down });

crosses_as!(Drive { 0 => Both, 1 => OpenDrain(pull) });

impl Crosses<'_> for BitShape {
    fn write(&self, to: &mut Writer<'_>) {
        self.zero.into_iter().chain(self.one).for_each(|time| to.put(time));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Ok(Self { zero: [from.take()?, from.take()?], one: [from.take()?, from.take()?] })
    }
}

/// No pin has this number.
const NO_PIN: u8 = 0;

impl Item for Shift {
    const SIZE: usize = 1 + 2 * (1 + 4) + 1;
}

impl Crosses<'_> for Shift {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.beats);
        for write in self.write {
            let (pin, bits) = write.map_or((NO_PIN, 0), |(pin, bits)| (pin.number(), bits));
            to.put(pin);
            to.put(bits);
        }
        to.put(self.read.map_or(NO_PIN, Pin::number));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        fn pin(from: &mut Reader<'_>) -> Result<Option<Pin>, Bad> {
            let mut ahead = from.clone();
            if ahead.take::<u8>()? == NO_PIN {
                *from = ahead;
                return Ok(None);
            }
            from.take().map(Some)
        }
        let beats = from.take()?;
        let mut write = [None; 2];
        for write in &mut write {
            let (pin, bits) = (pin(from)?, from.take()?);
            *write = pin.map(|pin| (pin, bits));
        }
        Ok(Self { beats, write, read: pin(from)? })
    }
}

crosses_as!(I2cAddress { 0 => Short(address), 1 => Long(address) });

crosses_as!(I2cAsk<'a> { 0 => Write(bytes), 1 => Read(count) });

impl Item for OnBus {
    const SIZE: usize = 2;
}

impl Crosses<'_> for OnBus {
    fn write(&self, to: &mut Writer<'_>) {
        let both: [u8; 2] = match *self {
            Self::Start => [0, 0],
            Self::Stop => [1, 0],
            Self::Byte { byte, is_taken: false } => [2, byte],
            Self::Byte { byte, is_taken: true } => [3, byte],
        };
        to.raw(&both);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Ok(match (from.take::<u8>()?, from.take::<u8>()?) {
            (0, 0) => Self::Start,
            (1, 0) => Self::Stop,
            (2, byte) => Self::Byte { byte, is_taken: false },
            (3, byte) => Self::Byte { byte, is_taken: true },
            _ => return Err(Bad),
        })
    }
}

crosses_whole!(SpiSettings { speed, mode, is_lowest_first, bits, select });

crosses_as!(SpiMode { 0 => Mode0, 1 => Mode1, 2 => Mode2, 3 => Mode3 });

crosses_as!(SerialPort { 0 => Main, 1 => Second });

crosses_as!(Ways { 0 => Hears, 1 => Talks, 2 => Both });

crosses_whole!(SerialSettings { baud, data, parity, stops, is_swapped, turns });

crosses_as!(DataBits { 0 => Six, 1 => Seven, 2 => Eight, 3 => Nine });

crosses_as!(Parity { 0 => None, 1 => Even, 2 => Odd });

crosses_as!(Stops { 0 => Half, 1 => One, 2 => OneAndHalf, 3 => Two });

crosses_as!(Flaw { 0 => Parity, 1 => Frame, 2 => Noise });

impl Crosses<'_> for (Pin, Level) {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
        to.put(self.1);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Ok((from.take()?, from.take()?))
    }
}

impl Crosses<'_> for [u8; 8] {
    fn write(&self, to: &mut Writer<'_>) {
        to.raw(self);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.raw(8)?.try_into().map_err(|_| Bad)
    }
}
