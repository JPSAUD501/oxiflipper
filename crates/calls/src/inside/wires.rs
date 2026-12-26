// SPDX-License-Identifier: GPL-3.0-only

//! The pins on top, what is on them, and the 5 V, on the side of the app.

use oxiflipper_kit::{
    BitShape, Drive, I2C_STEPS, I2c, I2cAddress, I2cStep, Lasts, ON_BUS, OneWire, PULSES, Pin, Pins, Power, Pull,
    Refusal, Serial, SerialPort, SerialSettings, Shift, Spi, SpiSettings,
    signal::{Level, Pulse},
};

use super::hardware::{Far, odd};
use crate::{
    Request,
    hardware::{Item, ROW, Rest, Row, pieces},
    wire::Crosses,
    wires::{I2cAsk, Steps, Ways, Wired},
};

const GROUP: Request<'static> = Request::Wired(Rest::FOLLOWS);

impl Far<'_, '_> {
    fn wire(&mut self, wired: Wired<'_>) -> Result<(), Refusal> {
        self.ask(GROUP, wired, |_| Ok(()))
    }

    fn find_wire<T: for<'r> Crosses<'r>>(&mut self, wired: Wired<'_>) -> Result<T, Refusal> {
        self.ask(GROUP, wired, |answer| answer.take())
    }

    fn read_wire(&mut self, wired: Wired<'_>, into: &mut [u8]) -> Result<(), Refusal> {
        self.ask(GROUP, wired, |answer| {
            into.copy_from_slice(answer.raw(into.len())?);
            Ok(())
        })
    }

    /// Gives as much as there is room for, and says how much that was.
    fn give<'b>(&mut self, bytes: &'b [u8], wired: impl Fn(&'b [u8]) -> Wired<'b>) -> Result<usize, Refusal> {
        let mut given = 0;
        for (piece, _) in pieces(bytes, ROW) {
            let count = usize::from(self.find_wire::<u16>(wired(piece))?).min(piece.len());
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

impl Pins for Far<'_, '_> {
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
        self.find_wire(Wired::Level(pin))
    }

    fn millivolts(&mut self, pin: Pin) -> Result<u16, Refusal> {
        self.find_wire(Wired::Millivolts(pin))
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
        self.find_wire(Wired::Wave { pin, frequency, duty })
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
            self.ask(GROUP, shift, |answer| {
                read.by_ref().take(words(piece)).try_for_each(|word| answer.take().map(|new| *word = new))
            })
        })
    }

    fn release(&mut self, pin: Pin) {
        self.wire(Wired::Release(pin)).ok();
    }
}

impl I2c for Far<'_, '_> {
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
        self.ask(GROUP, Wired::I2c { address, steps: asked }, |answer| {
            for step in steps {
                if let I2cStep::Read(into) = step {
                    into.copy_from_slice(answer.raw(into.len())?);
                }
            }
            Ok(())
        })
    }

    fn overhear(&mut self) -> Result<(), Refusal> {
        self.wire(Wired::Overhear)
    }
}

impl Spi for Far<'_, '_> {
    fn open(&mut self, settings: SpiSettings) -> Result<(), Refusal> {
        self.wire(Wired::OpenSpi(settings))
    }

    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        // The last piece that goes out and the first that comes back are one request, so a short exchange is only one.
        let (first, others) = read.split_at_mut(read.len().min(ROW));
        for (write, goes_on) in pieces(write, ROW) {
            let into = if goes_on { &mut [][..] } else { &mut *first };
            let goes_on = goes_on || !others.is_empty();
            self.read_wire(Wired::Spi { write, read: into.len() as u16, goes_on }, into)?;
        }
        let mut others = others.chunks_mut(ROW).peekable();
        while let Some(into) = others.next() {
            let goes_on = others.peek().is_some();
            self.read_wire(Wired::Spi { write: &[], read: into.len() as u16, goes_on }, into)?;
        }
        Ok(())
    }

    fn transfer(&mut self, bytes: &mut [u8]) -> Result<(), Refusal> {
        let mut all = bytes.chunks_mut(ROW).peekable();
        while let Some(piece) = all.next() {
            let goes_on = all.peek().is_some();
            let mut answer = self.say(|to| {
                to.put(GROUP);
                to.put(Wired::Transfer { bytes: piece, goes_on });
            })?;
            piece.copy_from_slice(answer.read()?.raw(piece.len()).map_err(odd)?);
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

impl Serial for Far<'_, '_> {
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

impl OneWire for Far<'_, '_> {
    fn open(&mut self, pin: Pin) -> Result<(), Refusal> {
        self.wire(Wired::OpenOneWire(pin))
    }

    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        if write.len().max(read.len()) > ON_BUS {
            return Err(Refusal::NotPossible);
        }
        self.read_wire(Wired::OneWire { write, read: read.len() as u16 }, read)
    }

    fn next(&mut self, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        self.find_wire(Wired::Next(after))
    }
}

impl Power for Far<'_, '_> {
    fn turn_on(&mut self) -> Result<(), Refusal> {
        self.wire(Wired::PowerOn)
    }

    fn restart(&mut self, off: u32) -> Result<(), Refusal> {
        self.wire(Wired::RestartPower { off })
    }

    fn is_on(&mut self) -> bool {
        self.find_wire(Wired::IsPowerOn).unwrap_or(false)
    }
}
