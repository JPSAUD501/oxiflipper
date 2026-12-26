// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;

use oxiflipper_kit::{
    App, BitShape, Bluetooth, By, ContactKeys, Drive, Hardware, I2C_STEPS, I2c, I2cAddress, I2cStep, Infrared, Lasts,
    Nfc, NoHardware, ON_BUS, OneWire, PULSES, Part, Pin, Pins, Power, Pull, Refusal, Rfid, Right, Serial, SerialPort,
    SerialSettings, Shift, Spi, SpiSettings, SubGhz, Terminal, Usb,
    signal::{Level, Pulse},
};

use super::{Firmware, Shared};
use crate::{
    REQUEST, Request,
    hardware::{Item, ROW, Rest, Row, pieces, read_answer},
    wire::{Bad, Crosses, Reader, Writer},
    wires::{I2cAsk, Steps, Ways, Wired},
};

/// The hardware, which is the firmware's. What the app does not name in [`App::RIGHTS`] would be refused, so it is not a
/// part of its program either.
pub(super) struct Outer<'a, 'f, A> {
    header: Header<'a, 'f>,
    none: NoHardware,
    app: PhantomData<A>,
}

impl<'a, 'f, A> Outer<'a, 'f, A> {
    pub fn new(firmware: &'a Shared<'f>) -> Self {
        Self { header: Header(firmware), none: NoHardware, app: PhantomData }
    }
}

impl<A: App> Hardware for Outer<'_, '_, A> {
    fn stop(&mut self, part: Part) {
        if A::RIGHTS.has(Right::Pins) {
            self.header.ask(Asked::Stop(part), |_| Ok(())).ok();
        }
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.none.keep_sending(part)
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        &mut self.none
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        &mut self.none
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        &mut self.none
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        &mut self.none
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        &mut self.none
    }

    fn usb(&mut self) -> &mut dyn Usb {
        &mut self.none
    }

    fn bluetooth(&mut self) -> &mut dyn Bluetooth {
        &mut self.none
    }

    fn pins(&mut self) -> &mut dyn Pins {
        if A::RIGHTS.has(Right::Pins) { &mut self.header } else { &mut self.none }
    }

    fn i2c(&mut self) -> &mut dyn I2c {
        if A::RIGHTS.has(Right::Pins) { &mut self.header } else { &mut self.none }
    }

    fn spi(&mut self) -> &mut dyn Spi {
        if A::RIGHTS.has(Right::Pins) { &mut self.header } else { &mut self.none }
    }

    fn serial(&mut self) -> &mut dyn Serial {
        if A::RIGHTS.has(Right::Pins) { &mut self.header } else { &mut self.none }
    }

    fn one_wire(&mut self) -> &mut dyn OneWire {
        if A::RIGHTS.has(Right::Pins) { &mut self.header } else { &mut self.none }
    }

    fn power(&mut self) -> &mut dyn Power {
        if A::RIGHTS.has(Right::Pins) { &mut self.header } else { &mut self.none }
    }

    fn terminal(&mut self) -> &mut dyn Terminal {
        &mut self.none
    }
}

/// The pins on top, what is on them, and the 5 V.
struct Header<'a, 'f>(&'a Shared<'f>);

enum Asked<'a> {
    Stop(Part),
    Wired(Wired<'a>),
}

/// No answer is like this.
fn odd(_: Bad) -> Refusal {
    Refusal::Damaged
}

/// Gives what the firmware wrote after the start of its answer.
fn ask<'d>(firmware: &'d mut dyn Firmware, asked: Asked<'_>) -> Result<Reader<'d>, Refusal> {
    let mut to = Writer::new(&mut firmware.desk()[..REQUEST]);
    match asked {
        Asked::Stop(part) => to.put(Request::Stop(part)),
        Asked::Wired(wired) => {
            to.put(Request::Wired(Rest::FOLLOWS));
            to.put(wired);
        }
    }
    let length = to.finish().ok_or(Refusal::NotPossible)?;
    let length = firmware.ask(length);
    let mut from = Reader::new(firmware.desk().get(..length).ok_or(Refusal::Damaged)?);
    read_answer(&mut from).map_err(odd)??;
    Ok(from)
}

impl Header<'_, '_> {
    /// Asks, and lets `hear` have the answer. Nothing comes of it while a call of [`Files`](oxiflipper_kit::Files) runs:
    /// the desk has what that one is about.
    fn ask<T>(&mut self, asked: Asked<'_>, hear: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>) -> Result<T, Refusal> {
        let mut firmware = self.0.try_borrow_mut().map_err(|_| Refusal::InUse(By::Other))?;
        let mut answer = ask(&mut **firmware, asked)?;
        hear(&mut answer).map_err(odd)
    }

    fn wire(&mut self, wired: Wired<'_>) -> Result<(), Refusal> {
        self.ask(Asked::Wired(wired), |_| Ok(()))
    }

    fn find<T: for<'r> Crosses<'r>>(&mut self, wired: Wired<'_>) -> Result<T, Refusal> {
        self.ask(Asked::Wired(wired), |answer| answer.take())
    }

    fn read(&mut self, wired: Wired<'_>, into: &mut [u8]) -> Result<(), Refusal> {
        self.ask(Asked::Wired(wired), |answer| {
            into.copy_from_slice(answer.raw(into.len())?);
            Ok(())
        })
    }

    /// Gives as much as there is room for, and says how much that was.
    fn give<'b>(&mut self, bytes: &'b [u8], wired: impl Fn(&'b [u8]) -> Wired<'b>) -> Result<usize, Refusal> {
        let mut given = 0;
        for (piece, _) in pieces(bytes, ROW) {
            let count = usize::from(self.find::<u16>(wired(piece))?).min(piece.len());
            given += count;
            if count < piece.len() {
                break;
            }
        }
        Ok(given)
    }
}

fn row<T: Item>(values: &[T]) -> Result<Row<'_, T>, Refusal> {
    Row::new(values).ok_or(Refusal::NotPossible)
}

impl Pins for Header<'_, '_> {
    fn watch(&mut self, pin: Pin, pull: Pull) -> Result<(), Refusal> {
        self.wire(Wired::Watch { pin, pull })
    }

    fn listen(&mut self, pin: Pin, pull: Pull, silence: u32) -> Result<(), Refusal> {
        self.wire(Wired::Listen { pin, pull, silence })
    }

    fn ask(&mut self, pin: Pin, low: u32, silence: u32) -> Result<(), Refusal> {
        self.wire(Wired::Ask { pin, low, silence })
    }

    fn level(&mut self, pin: Pin) -> Result<Level, Refusal> {
        self.find(Wired::Level(pin))
    }

    fn millivolts(&mut self, pin: Pin) -> Result<u16, Refusal> {
        self.find(Wired::Millivolts(pin))
    }

    fn sample(&mut self, pins: &[Pin], rate: u32) -> Result<(), Refusal> {
        self.wire(Wired::Sample { pins: row(pins)?, rate })
    }

    fn drive(&mut self, pin: Pin, how: Drive, level: Level) -> Result<(), Refusal> {
        self.wire(Wired::Drive { pin, how, level })
    }

    fn set(&mut self, pin: Pin, level: Level) -> Result<(), Refusal> {
        self.wire(Wired::Set(pin, level))
    }

    fn oppose(&mut self, pin: Pin, other: Pin) -> Result<(), Refusal> {
        self.wire(Wired::Oppose(pin, other))
    }

    fn pulses(&mut self, pin: Pin, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal> {
        if pulses.len() > PULSES {
            return Err(Refusal::NotPossible);
        }
        pieces(pulses, Pulse::MOST)
            .try_for_each(|(piece, goes_on)| self.wire(Wired::Pulses { pin, pulses: row(piece)?, lasts, goes_on }))
    }

    fn bits(&mut self, pin: Pin, shape: BitShape, bytes: &[u8]) -> Result<(), Refusal> {
        pieces(bytes, ROW).try_for_each(|(bytes, goes_on)| self.wire(Wired::Bits { pin, shape, bytes, goes_on }))
    }

    fn wave(&mut self, pin: Pin, frequency: u32, duty: u32) -> Result<u32, Refusal> {
        self.find(Wired::Wave { pin, frequency, duty })
    }

    fn sound(&mut self, pin: Pin) -> Result<(), Refusal> {
        self.wire(Wired::Sound(pin))
    }

    fn shift(&mut self, clock: Pin, speed: u32, steps: &[Shift], read: &mut [u32]) -> Result<(), Refusal> {
        let words = |steps: &[Shift]| steps.iter().filter(|step| step.read.is_some()).count();
        // The first pieces are out before the firmware sees the others.
        let is_right = steps.iter().all(|step| (1..=32).contains(&step.beats));
        if read.len() < words(steps) || !is_right {
            return Err(Refusal::NotPossible);
        }
        let mut read = read.iter_mut();
        pieces(steps, Shift::MOST).try_for_each(|(piece, _)| {
            let shift = Wired::Shift { clock, speed, steps: row(piece)? };
            self.ask(Asked::Wired(shift), |answer| {
                read.by_ref().take(words(piece)).try_for_each(|word| answer.take().map(|new| *word = new))
            })
        })
    }

    fn release(&mut self, pin: Pin) {
        self.wire(Wired::Release(pin)).ok();
    }
}

impl I2c for Header<'_, '_> {
    fn open(&mut self, speed: u32) -> Result<(), Refusal> {
        self.wire(Wired::OpenI2c { speed })
    }

    fn exchange(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        self.steps(I2cAddress::Short(address), &mut [I2cStep::Write(write), I2cStep::Read(read)])
    }

    fn steps(&mut self, address: I2cAddress, steps: &mut [I2cStep<'_>]) -> Result<(), Refusal> {
        if steps.len() > I2C_STEPS {
            return Err(Refusal::NotPossible);
        }
        let mut asked = [I2cAsk::Read(0); I2C_STEPS];
        let mut count = 0;
        for (place, step) in asked.iter_mut().zip(&*steps) {
            *place = match step {
                I2cStep::Write(bytes) => I2cAsk::Write(bytes),
                I2cStep::Read(into) => {
                    count += into.len();
                    I2cAsk::Read(into.len().try_into().map_err(|_| Refusal::NotPossible)?)
                }
            };
        }
        if count > ON_BUS {
            return Err(Refusal::NotPossible);
        }
        let asked = Steps::new(asked.into_iter().take(steps.len())).ok_or(Refusal::NotPossible)?;
        let mut firmware = self.0.try_borrow_mut().map_err(|_| Refusal::InUse(By::Other))?;
        let mut answer = ask(&mut **firmware, Asked::Wired(Wired::I2c { address, steps: asked }))?;
        for step in steps {
            if let I2cStep::Read(into) = step {
                into.copy_from_slice(answer.raw(into.len()).map_err(odd)?);
            }
        }
        Ok(())
    }

    fn overhear(&mut self) -> Result<(), Refusal> {
        self.wire(Wired::Overhear)
    }
}

impl Spi for Header<'_, '_> {
    fn open(&mut self, settings: SpiSettings) -> Result<(), Refusal> {
        self.wire(Wired::OpenSpi(settings))
    }

    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        // The last piece that goes out and the first that comes back are one request, so a short exchange is only one.
        let (first, others) = read.split_at_mut(read.len().min(ROW));
        for (write, goes_on) in pieces(write, ROW) {
            let into = if goes_on { &mut [][..] } else { &mut *first };
            let goes_on = goes_on || !others.is_empty();
            self.read(Wired::Spi { write, read: into.len() as u16, goes_on }, into)?;
        }
        let mut others = others.chunks_mut(ROW).peekable();
        while let Some(into) = others.next() {
            let goes_on = others.peek().is_some();
            self.read(Wired::Spi { write: &[], read: into.len() as u16, goes_on }, into)?;
        }
        Ok(())
    }

    fn transfer(&mut self, bytes: &mut [u8]) -> Result<(), Refusal> {
        let mut all = bytes.chunks_mut(ROW).peekable();
        while let Some(piece) = all.next() {
            let goes_on = all.peek().is_some();
            let mut firmware = self.0.try_borrow_mut().map_err(|_| Refusal::InUse(By::Other))?;
            let mut answer = ask(&mut **firmware, Asked::Wired(Wired::Transfer { bytes: piece, goes_on }))?;
            piece.copy_from_slice(answer.raw(piece.len()).map_err(odd)?);
        }
        Ok(())
    }

    fn follow(&mut self, settings: SpiSettings) -> Result<(), Refusal> {
        self.wire(Wired::Follow(settings))
    }

    fn reply(&mut self, bytes: &[u8]) -> Result<usize, Refusal> {
        self.give(bytes, Wired::Reply)
    }
}

impl Serial for Header<'_, '_> {
    fn listen(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal> {
        self.wire(Wired::OpenSerial(port, Ways::Hears, settings))
    }

    fn open(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal> {
        self.wire(Wired::OpenSerial(port, Ways::Both, settings))
    }

    fn talk(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal> {
        self.wire(Wired::OpenSerial(port, Ways::Talks, settings))
    }

    fn write(&mut self, port: SerialPort, bytes: &[u8]) -> Result<usize, Refusal> {
        self.give(bytes, |piece| Wired::Write(port, piece))
    }

    fn close(&mut self, port: SerialPort) {
        self.wire(Wired::Close(port)).ok();
    }
}

impl OneWire for Header<'_, '_> {
    fn open(&mut self, pin: Pin) -> Result<(), Refusal> {
        self.wire(Wired::OpenOneWire(pin))
    }

    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        if write.len().max(read.len()) > ON_BUS {
            return Err(Refusal::NotPossible);
        }
        self.read(Wired::OneWire { write, read: read.len() as u16 }, read)
    }

    fn next(&mut self, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        self.find(Wired::Next(after))
    }
}

impl Power for Header<'_, '_> {
    fn turn_on(&mut self) -> Result<(), Refusal> {
        self.wire(Wired::PowerOn)
    }

    fn restart(&mut self, off: u32) -> Result<(), Refusal> {
        self.wire(Wired::RestartPower { off })
    }

    fn is_on(&mut self) -> bool {
        self.find(Wired::IsPowerOn).unwrap_or(false)
    }
}
