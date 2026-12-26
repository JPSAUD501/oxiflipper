// SPDX-License-Identifier: GPL-3.0-only

//! The buses on the pins. A transfer takes its bus out of the state for as long as it goes, and drops it when somebody takes
//! the pins away meanwhile.

use embassy_stm32::{
    i2c::{Address, Error},
    spi::{MODE_0, MODE_1, MODE_2, MODE_3},
};
use embedded_hal::i2c::Operation;
use oxiflipper_calls::{I2cAsk, Ways};
use oxiflipper_header::{Line, Parity, Said, Stop, Walk, Wrong};
use oxiflipper_kit::{
    Ban, DataBits, Flaw, I2C_STEPS, I2cAddress, Missing, Parity as KitParity, SerialSettings, SpiMode, SpiSettings,
    Stops,
};

use super::*;
use crate::header::{
    one_wire::Asks,
    serial::{self, Came, Closed, Which, Whole, Wiring},
    spy::Spies,
    wires::{Chip, Chips, Format, NoBus},
};

pub struct OnI2c {
    does: Bus,
    pub loan: Loan,
}

enum Bus {
    Asks(Chips<'static>, u32),
    Hears {
        spies: Spies<'static>,
        /// When it may hear more, so that a bus that never rests leaves the core to others.
        next: Instant,
        /// When the app was told last.
        told: Instant,
    },
}

pub struct OnSpi {
    pub chip: Chip<'static>,
    /// How many bytes a word has.
    size: usize,
    pub parts: Parts,
    pub loan: Loan,
}

pub struct Serial {
    pub port: Whole,
    pub parts: Parts,
    pub talks: bool,
    pub loan: Loan,
}

pub struct OneWire {
    asks: Asks<'static>,
    pub pin: Wire,
    pub loan: Loan,
}

const NEEDS_KEY: Refusal = Refusal::NotAllowed(Ban::Key);
/// How long a chip on I2C may hold the clock in one go, on top of what the bytes take.
const HOLDS: Duration = Duration::from_millis(100);
/// The longest that the bus itself waits, which is more than all of it with the slowest clock.
const LONGEST: Duration = Duration::from_secs(3);
/// How often [`Spies`] may hear more.
const SPIES: Duration = Duration::from_millis(10);

impl OnI2c {
    pub const PARTS: Parts = Parts::pins([Wire::C0, Wire::C1]).and(Parts::I2C).and(Parts::line(0)).and(Parts::line(1));

    /// When it has to be looked at again.
    pub fn go_on(&mut self, was_missed: &mut bool) -> Option<Instant> {
        let Bus::Hears { spies, next, .. } = &mut self.does else { return None };
        let now = Instant::now();
        if now >= *next {
            *was_missed |= spies.go_on();
            *next = now + SPIES;
        }
        Some(*next)
    }

    pub fn heard(&mut self, context: &Context<'_>, room: &mut Room, soon: &mut Option<Instant>) -> Option<Fresh> {
        let Bus::Hears { spies, told, .. } = &mut self.does else { return None };
        spies.wakes(context.waker());
        if spies.is_silent() {
            return None;
        }
        let now = Instant::now();
        if now < *told + SPIES {
            sooner(soon, *told + SPIES);
            return None;
        }
        *told = now;
        let mut heard = [OnBus::Start; 256];
        let mut count = 0;
        while count < heard.len()
            && let Some(said) = spies.next()
        {
            heard[count] = match said {
                Said::Start => OnBus::Start,
                Said::Byte { byte, is_taken } => OnBus::Byte { byte, is_taken },
                Said::Stop => OnBus::Stop,
            };
            count += 1;
        }
        *room = Room::OnBus(heard);
        Some(Fresh::OnBus(count))
    }
}

impl AppWires {
    async fn take_i2c(&self) -> Result<Loan, Refusal> {
        let had = self.with(|state| {
            state.check(OnI2c::PARTS, Part::I2c)?;
            state.bus_broken = false;
            Ok(state.i2c.take().map(|i2c| i2c.loan))
        })?;
        match had {
            Some(loan) => Ok(loan),
            None => self.lend(OnI2c::PARTS).await,
        }
    }

    pub(super) async fn open_i2c(&self, hertz: u32) -> Result<(), Refusal> {
        let loan = self.take_i2c().await?;
        let chips = Chips::new(&loan, hertz, LONGEST).map_err(|why| match why {
            NoBus::Refused(why) => refused(why),
            NoBus::Low(_) => Refusal::Damaged,
        })?;
        self.with(|state| state.i2c = Some(OnI2c { does: Bus::Asks(chips, hertz), loan }));
        Ok(())
    }

    pub(super) async fn overhear(&self) -> Result<(), Refusal> {
        let loan = self.take_i2c().await?;
        let spies = Spies::new(&loan).map_err(refused)?;
        let now = Instant::now();
        self.with(|state| state.i2c = Some(OnI2c { does: Bus::Hears { spies, next: now + SPIES, told: now }, loan }));
        Ok(())
    }

    pub(super) async fn talk(
        &self,
        address: I2cAddress,
        steps: &[I2cAsk<'_>],
        words: &mut Words,
        to: &mut Writer<'_>,
    ) -> Result<(), Refusal> {
        let address = match address {
            I2cAddress::Short(address) => Address::SevenBit(address),
            I2cAddress::Long(address) => Address::TenBit(address),
        };
        // Nothing at all is to ask whether the chip is there.
        let mut all = [const { Operation::Write(&[]) }; I2C_STEPS];
        let (mut count, mut bytes, mut read) = (0, 0, 0);
        let mut room = &mut words.0[..];
        for step in steps {
            all[count] = match *step {
                I2cAsk::Write([]) | I2cAsk::Read(0) => continue,
                I2cAsk::Write(write) => {
                    bytes += write.len();
                    Operation::Write(write)
                }
                I2cAsk::Read(count) => {
                    let (into, rest) = room.split_at_mut_checked(count.into()).ok_or(Refusal::NotPossible)?;
                    room = rest;
                    read += into.len();
                    Operation::Read(into)
                }
            };
            count += 1;
        }
        let mut i2c = self.with(|state| match &state.i2c {
            Some(OnI2c { does: Bus::Asks(..), .. }) => state.i2c.take().ok_or(NEEDS_KEY),
            Some(_) => Err(Refusal::NotPossible),
            None => Err(NEEDS_KEY),
        })?;
        let Bus::Asks(chips, hertz) = &mut i2c.does else { return Err(Refusal::NotPossible) };
        // The addresses take two bytes at most, and every byte nine bits.
        let bits = (bytes + read + 2 * I2C_STEPS) as u64 * 9;
        let patience = HOLDS + Duration::from_micros(bits * 1_000_000 / u64::from(*hertz));
        let done = unless_lost(&i2c.loan, pin!(chips.talk(address, &mut all[..count.max(1)], patience))).await;
        let Some(done) = done else {
            self.with(|state| state.lose(Part::I2c));
            return Err(OTHER);
        };
        self.with(|state| state.i2c = Some(i2c));
        done.map_err(|why| match why {
            Error::Nack => Refusal::Missing(Missing::Chip),
            _ => Refusal::Damaged,
        })?;
        to.raw(&words.0[..read]);
        Ok(())
    }

    pub(super) async fn open_spi(&self, settings: SpiSettings) -> Result<(), Refusal> {
        let select = settings.select.map(wired);
        let pins = Parts::pins([Wire::A7, Wire::A6, Wire::B3]);
        if select.is_some_and(|pin| pins.has(Parts::pin(pin))) {
            return Err(Refusal::NotPossible);
        }
        let parts = select.map_or(pins, |pin| pins.and(Parts::pin(pin))).and(Parts::SPI);
        let had = self.with(|state| {
            state.check(parts, Part::Spi)?;
            Ok(state.spi.take().filter(|spi| spi.parts == parts).map(|spi| spi.loan))
        })?;
        let loan = match had {
            Some(loan) => loan,
            None => self.lend(parts).await?,
        };
        let format = Format {
            hertz: settings.speed,
            mode: match settings.mode {
                SpiMode::Mode0 => MODE_0,
                SpiMode::Mode1 => MODE_1,
                SpiMode::Mode2 => MODE_2,
                SpiMode::Mode3 => MODE_3,
            },
            bits: settings.bits,
            is_lowest_first: settings.is_lowest_first,
            select,
        };
        self.with(|state| {
            let chip = Chip::new(&self.header(state, &loan, parts)?, format).map_err(refused)?;
            state.spi = Some(OnSpi { chip, size: format.size(), parts, loan });
            Ok(())
        })
    }

    pub(super) async fn exchange(
        &self,
        write: &[u8],
        read: u16,
        goes_on: bool,
        words: &mut Words,
        to: &mut Writer<'_>,
    ) -> Result<(), Refusal> {
        let read = usize::from(read);
        let place = words.0.get_mut(..write.len()).ok_or(Refusal::NotPossible)?;
        place.copy_from_slice(write);
        self.on_spi([write.len(), read], goes_on, async |chip| {
            chip.swap(words, write.len()).await?;
            words.0[..read].fill(0xFF);
            chip.swap(words, read).await
        })
        .await?;
        to.raw(&words.0[..read]);
        Ok(())
    }

    pub(super) async fn transfer(
        &self,
        bytes: &[u8],
        goes_on: bool,
        words: &mut Words,
        to: &mut Writer<'_>,
    ) -> Result<(), Refusal> {
        let place = words.0.get_mut(..bytes.len()).ok_or(Refusal::NotPossible)?;
        place.copy_from_slice(bytes);
        self.on_spi([bytes.len(), 0], goes_on, async |chip| chip.swap(words, bytes.len()).await).await?;
        to.raw(&words.0[..bytes.len()]);
        Ok(())
    }

    /// Between two pieces the chip stays chosen. `lengths` are those of both ways, in bytes.
    async fn on_spi(
        &self,
        lengths: [usize; 2],
        goes_on: bool,
        work: impl AsyncFnOnce(&mut Chip<'static>) -> Result<(), header::Refusal>,
    ) -> Result<(), Refusal> {
        let mut spi = self.with(|state| state.spi.take()).ok_or(NEEDS_KEY)?;
        let done = if lengths.iter().all(|length| length % spi.size == 0 && *length <= Words::MOST) {
            spi.chip.select();
            unless_lost(&spi.loan, pin!(work(&mut spi.chip))).await
        } else {
            Some(Err(header::Refusal::Unable))
        };
        let Some(done) = done else {
            drop(spi);
            self.with(|state| state.lose(Part::Spi));
            return Err(OTHER);
        };
        if !goes_on || done.is_err() {
            spi.chip.let_go();
        }
        self.with(|state| state.spi = Some(spi));
        done.map_err(refused)
    }

    pub(super) async fn open_serial(
        &self,
        port: SerialPort,
        ways: Ways,
        settings: SerialSettings,
    ) -> Result<(), Refusal> {
        let (which, part) = match port {
            SerialPort::Main => (Which::Usart, Parts::USART),
            SerialPort::Second => (Which::Lpuart, Parts::LPUART),
        };
        let mut pins = port.pins().map(wired);
        if settings.is_swapped {
            pins.reverse();
        }
        let (ways, used, talks) = match ways {
            Ways::Hears => (serial::Ways::Hears, &pins[1..], false),
            Ways::Talks => (serial::Ways::Speaks, &pins[..1], true),
            Ways::Both => (serial::Ways::Both, &pins[..], true),
        };
        let mut parts = used.iter().fold(part, |parts, pin| parts.and(Parts::pin(*pin)));
        // One that only hears never talks, so nobody has to say when.
        let turns = settings.turns.filter(|_| talks).map(|(pin, level)| (wired(pin), on_chip(level)));
        if let Some((pin, _)) = turns {
            if parts.has(Parts::pin(pin)) {
                return Err(Refusal::NotPossible);
            }
            parts = parts.and(Parts::pin(pin));
        }
        let had = self.with(|state| {
            state.check(parts, Part::Serial)?;
            let other = state.serial[1 - port as usize].as_ref();
            // Its own part is not among them, so what is left are the pins.
            if other.is_some_and(|other| other.parts.meets(parts)) {
                return Err(Refusal::InUse(By::App(Part::Serial)));
            }
            state.sent[port as usize] = false;
            Ok(state.serial[port as usize].take().filter(|port| port.parts == parts).map(|port| port.loan))
        })?;
        let loan = match had {
            Some(loan) => loan,
            None => self.lend(parts).await?,
        };
        let line = Line {
            speed: settings.baud,
            bits: match settings.data {
                DataBits::Six => 6,
                DataBits::Seven => 7,
                DataBits::Eight => 8,
                DataBits::Nine => 9,
            },
            parity: match settings.parity {
                KitParity::None => Parity::None,
                KitParity::Even => Parity::Even,
                KitParity::Odd => Parity::Odd,
            },
            stop: match settings.stops {
                Stops::Half => Stop::Half,
                Stops::One => Stop::One,
                Stops::OneAndHalf => Stop::OneAndHalf,
                Stops::Two => Stop::Two,
            },
        };
        let wiring = Wiring { ways, is_swapped: settings.is_swapped, turns };
        self.with(|state| {
            let header = self.header(state, &loan, parts)?;
            let whole = Whole::new(&header, which, line, wiring).map_err(|why| match why {
                Closed::Refused(why) => refused(why),
                Closed::Unfit(_) => Refusal::NotPossible,
            })?;
            state.serial[port as usize] = Some(Serial { port: whole, parts, talks, loan });
            Ok(())
        })
    }

    pub(super) async fn open_one_wire(&self, pin: KitPin) -> Result<(), Refusal> {
        let pin = wired(pin);
        let parts = Parts::pin(pin);
        let had = self.with(|state| {
            state.check(parts, Part::OneWire)?;
            Ok(state.one_wire.take().filter(|wire| wire.pin == pin).map(|wire| wire.loan))
        })?;
        let loan = match had {
            Some(loan) => loan,
            None => self.lend(parts).await?,
        };
        self.with(|state| {
            let asks = Asks::new(&self.header(state, &loan, parts)?, pin).map_err(refused)?;
            state.one_wire = Some(OneWire { asks, pin, loan });
            Ok(())
        })
    }

    async fn with_one_wire<T>(
        &self,
        work: impl AsyncFnOnce(&mut Asks<'static>) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let mut wire = self.with(|state| state.one_wire.take()).ok_or(NEEDS_KEY)?;
        let Some(done) = unless_lost(&wire.loan, pin!(work(&mut wire.asks))).await else {
            drop(wire);
            self.with(|state| state.lose(Part::OneWire));
            return Err(OTHER);
        };
        self.with(|state| state.one_wire = Some(wire));
        done
    }

    pub(super) async fn on_one_wire(
        &self,
        write: &[u8],
        read: u16,
        words: &mut Words,
        to: &mut Writer<'_>,
    ) -> Result<(), Refusal> {
        let into = words.0.get_mut(..read.into()).ok_or(Refusal::NotPossible)?;
        self.with_one_wire(async |wire| {
            wake(wire).await?;
            for byte in write {
                put(wire, *byte).await;
            }
            for byte in &mut *into {
                *byte = 0;
                for bit in 0..8 {
                    *byte |= u8::from(get(wire).await) << bit;
                }
            }
            Ok(())
        })
        .await?;
        to.raw(into);
        Ok(())
    }

    pub(super) async fn next_chip(&self, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        self.with_one_wire(async |wire| {
            let walk = match after {
                None => Walk::to_the_first(),
                Some(number) => {
                    // The chip itself may be gone, and its way still says where the next one is.
                    let mut known = Walk::along(number);
                    follow(wire, &mut known).await?;
                    match known.to_the_next() {
                        Some(walk) => walk,
                        None => return Ok(None),
                    }
                }
            };
            let mut walk = walk;
            follow(wire, &mut walk).await?;
            if walk.is_whole() { Ok(Some(walk.found())) } else { Err(Refusal::Damaged) }
        })
        .await
    }
}

/// Everybody on the wire begins anew, and says that they are there. The times are those of every data sheet, in
/// microseconds, as upstream has them.
async fn wake(wire: &mut Asks<'_>) -> Result<(), Refusal> {
    let is_high = wire.slot(480, 70, 410).await;
    if is_high { Err(Refusal::Missing(Missing::Chip)) } else { Ok(()) }
}

async fn put(wire: &mut Asks<'_>, byte: u8) {
    for bit in 0..8 {
        put_bit(wire, byte >> bit & 1 == 1).await;
    }
}

async fn put_bit(wire: &mut Asks<'_>, is_one: bool) {
    let (low, rest) = if is_one { (9, 64) } else { (64, 14) };
    wire.slot(low, 0, rest).await;
}

async fn get(wire: &mut Asks<'_>) -> bool {
    wire.slot(9, 6, 55).await
}

/// All of them say their number together, bit by bit, and those that are on another way go silent.
async fn follow(wire: &mut Asks<'_>, walk: &mut Walk) -> Result<(), Refusal> {
    const SEARCH: u8 = 0xF0;
    wake(wire).await?;
    put(wire, SEARCH).await;
    for _ in 0..Walk::BITS {
        let has_zero = !get(wire).await;
        let has_one = !get(wire).await;
        let Some(bit) = walk.step(has_zero, has_one) else { break };
        put_bit(wire, bit).await;
    }
    Ok(())
}

impl State {
    /// How many of them there was room for.
    pub(super) fn write(&mut self, port: SerialPort, bytes: &[u8]) -> Result<u16, Refusal> {
        let count = self.serial[port as usize].as_mut().and_then(|port| port.port.say(bytes)).ok_or(NEEDS_KEY)?;
        if count > 0 {
            // That all is out is said when this is too.
            self.sent[port as usize] = false;
        }
        Ok(count as u16)
    }

    pub(super) fn close(&mut self, port: SerialPort) {
        self.serial[port as usize] = None;
        self.sent[port as usize] = false;
    }
}

impl Serial {
    pub fn hear(&mut self, context: &mut Context<'_>, room: &mut Room, channel: u8) -> Option<Fresh> {
        let hears = self.port.hears()?;
        loop {
            if hears.poll_ready(context).is_pending() {
                return None;
            }
            let mut bytes = [0; 512];
            let Some(came) = hears.look(&mut bytes) else { continue };
            return Some(Fresh::Small(match came {
                Came::Bytes(count) => {
                    *room = Room::Bytes(bytes);
                    return Some(Fresh::Bytes(channel, count));
                }
                Came::Late(_) | Came::Wrong(Wrong::Missed) => Told::Broken(Part::Serial, channel),
                Came::Wrong(Wrong::Parity) => Told::Flawed(channel, Flaw::Parity),
                Came::Wrong(Wrong::Frame) => Told::Flawed(channel, Flaw::Frame),
                Came::Wrong(Wrong::Noise) => Told::Flawed(channel, Flaw::Noise),
                Came::Quiet => Told::Pause(channel),
            }));
        }
    }
}
