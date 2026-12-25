// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, BitShape, By, Drive, I2c, Lasts, Missing, Nature, News, OneWire, Part, Pin, Pins, Power, Pull, Refusal, Right,
    Serial, SerialPort, SerialSettings, Spi, SpiSettings,
    signal::{Level, Pulse},
};

use super::{Act, Does, Hears, PinDoes, PinUse, Tools, length};

impl Tools<'_> {
    /// Whether this part can have the pin.
    fn check_pin(&self, pin: Pin, part: Part) -> Result<(), Refusal> {
        if matches!(pin, Pin::Swc | Pin::Sio) && !self.bench.is_debugging {
            return Err(Refusal::NotAllowed(Ban::Debugging));
        }
        match self.bench.pins.get(&pin) {
            Some(with) if with.by != part => Err(Refusal::InUse(By::App(with.by))),
            _ => Ok(()),
        }
    }

    fn give(&mut self, pin: Pin, by: Part, does: PinDoes) {
        self.bench.pins.insert(pin, PinUse { by, does });
    }

    fn look(&mut self, pin: Pin, does: PinDoes) -> Result<(), Refusal> {
        self.check(Part::Pins, Right::Pins, Nature::Listens)?;
        self.check_pin(pin, Part::Pins)?;
        self.listen(Part::Pins, Right::Pins, Hears::Pins)?;
        self.give(pin, Part::Pins, does);
        Ok(())
    }

    fn driven(&mut self, pin: Pin) -> Result<&mut Level, Refusal> {
        match self.bench.pins.get_mut(&pin) {
            Some(PinUse { by: Part::Pins, does: PinDoes::Drives(level) }) => Ok(level),
            _ => Err(Refusal::NotAllowed(Ban::Key)),
        }
    }

    /// The device has this bus.
    fn open_bus(&mut self, part: Part, pins: &[Pin], is_driven: bool) -> Result<(), Refusal> {
        let nature = if is_driven { Nature::Serves } else { Nature::Listens };
        self.check(part, Right::Pins, nature)?;
        pins.iter().try_for_each(|pin| self.check_pin(*pin, part))?;
        if is_driven {
            self.serve(part, Right::Pins, nature, Does::Drives, Act::IsDevice(part))?;
        } else {
            self.listen(part, Right::Pins, Hears::Bus)?;
        }
        pins.iter().for_each(|pin| self.give(*pin, part, PinDoes::Bus { is_driven }));
        Ok(())
    }

    /// Asks what is on the bus. After its answer a bus is high.
    fn ask_bus(&mut self, part: Part, say: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        if self.bench.is_locked {
            return Err(Refusal::NotAllowed(Ban::Locked));
        }
        if !self.bench.uses(part) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        let answer = self.bench.ask(part, say, self.now);
        read.fill(0xFF);
        let answer = answer.ok_or(Refusal::Missing(Missing::Chip))?;
        read.iter_mut().zip(answer).for_each(|(into, byte)| *into = byte);
        Ok(())
    }
}

impl Pins for Tools<'_> {
    fn watch(&mut self, pin: Pin, pull: Pull) -> Result<(), Refusal> {
        self.look(pin, PinDoes::Watches(pull))
    }

    fn listen(&mut self, pin: Pin, pull: Pull) -> Result<(), Refusal> {
        self.look(pin, PinDoes::Hears(pull))
    }

    fn level(&mut self, pin: Pin) -> Result<Level, Refusal> {
        let outside = self.bench.levels.get(&pin).copied();
        match self.bench.pins.get(&pin).map(|with| with.does) {
            Some(PinDoes::Drives(level)) => Ok(level),
            Some(PinDoes::Watches(pull) | PinDoes::Hears(pull)) => {
                Ok(outside.unwrap_or(if pull == Pull::Up { Level::High } else { Level::Low }))
            }
            Some(PinDoes::Bus { .. }) | None => Err(Refusal::NotPossible),
        }
    }

    fn millivolts(&mut self, pin: Pin) -> Result<u16, Refusal> {
        self.check(Part::Pins, Right::Pins, Nature::Listens)?;
        self.check_pin(pin, Part::Pins)?;
        if !pin.can_measure() {
            return Err(Refusal::NotPossible);
        }
        Ok(self.bench.millivolts.get(&pin).copied().unwrap_or(0))
    }

    fn sample(&mut self, pins: &[Pin], rate: u32) -> Result<(), Refusal> {
        self.check(Part::Pins, Right::Pins, Nature::Listens)?;
        pins.iter().try_for_each(|pin| self.check_pin(*pin, Part::Pins))?;
        if pins.is_empty() || rate == 0 || !pins.iter().all(|pin| pin.can_measure()) {
            return Err(Refusal::NotPossible);
        }
        self.bench.is_sampling = true;
        self.listen(Part::Pins, Right::Pins, Hears::Pins)
    }

    fn drive(&mut self, pin: Pin, how: Drive, level: Level) -> Result<(), Refusal> {
        self.check(Part::Pins, Right::Pins, Nature::Serves)?;
        self.check_pin(pin, Part::Pins)?;
        self.serve(Part::Pins, Right::Pins, Nature::Serves, Does::Drives, Act::Drives(pin, how, level))?;
        self.give(pin, Part::Pins, PinDoes::Drives(level));
        Ok(())
    }

    fn set(&mut self, pin: Pin, level: Level) -> Result<(), Refusal> {
        *self.driven(pin)? = level;
        self.bench.log(self.now, Act::Sets(pin, level));
        Ok(())
    }

    fn pulses(&mut self, pin: Pin, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal> {
        let level = self.driven(pin)?;
        *level = pulses.last().map_or(*level, |pulse| pulse.level());
        let time = length(pulses.iter().copied());
        let time = match lasts {
            Lasts::Once => Some(time),
            Lasts::Times(times) => Some(time * u32::from(times.max(1))),
            Lasts::WhileHeld | Lasts::UntilStopped => None,
        };
        self.bench.later.extend(time.map(|time| (self.now + time, News::PulsesOver(pin))));
        self.bench.log(self.now, Act::PinPulses(pin, pulses.to_vec(), lasts));
        Ok(())
    }

    fn bits(&mut self, pin: Pin, shape: BitShape, bytes: &[u8]) -> Result<(), Refusal> {
        *self.driven(pin)? = Level::Low;
        self.bench.later.push((self.now + 1, News::PulsesOver(pin)));
        self.bench.log(self.now, Act::Bits(pin, shape, bytes.to_vec()));
        Ok(())
    }

    fn wave(&mut self, pin: Pin, frequency: u32, duty: u32) -> Result<u32, Refusal> {
        self.driven(pin)?;
        if !(pin.has_wave() && (1..=32_000_000).contains(&frequency) && duty <= 1_000_000) {
            return Err(Refusal::NotPossible);
        }
        self.bench.log(self.now, Act::Wave(pin, frequency, duty));
        Ok(frequency)
    }

    fn sound(&mut self, pin: Pin) -> Result<(), Refusal> {
        self.driven(pin)?;
        if !pin.has_wave() {
            return Err(Refusal::NotPossible);
        }
        self.bench.log(self.now, Act::SoundOn(pin));
        Ok(())
    }

    fn release(&mut self, pin: Pin) {
        if self.bench.pins.get(&pin).is_some_and(|with| with.by == Part::Pins) {
            self.bench.pins.remove(&pin);
        }
    }
}

impl I2c for Tools<'_> {
    fn open(&mut self, speed: u32) -> Result<(), Refusal> {
        if !(10_000..=1_000_000).contains(&speed) {
            return Err(Refusal::NotPossible);
        }
        self.open_bus(Part::I2c, &[Pin::C1, Pin::C0], false)
    }

    fn exchange(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        self.ask_bus(Part::I2c, &[&[address], write].concat(), read)
    }
}

impl Spi for Tools<'_> {
    fn open(&mut self, settings: SpiSettings) -> Result<(), Refusal> {
        self.open_bus(Part::Spi, &[Pin::A7, Pin::A6, Pin::B3, settings.select], true)
    }

    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        // Nothing on this bus says whether a chip is there.
        match self.ask_bus(Part::Spi, write, read) {
            Err(Refusal::Missing(Missing::Chip)) => Ok(()),
            done => done,
        }
    }

    fn transfer(&mut self, bytes: &mut [u8]) -> Result<(), Refusal> {
        let write = bytes.to_vec();
        Spi::exchange(self, &write, bytes)
    }
}

impl Tools<'_> {
    fn open_port(&mut self, port: SerialPort, settings: SerialSettings, talks: bool) -> Result<(), Refusal> {
        if !(1..=4_000_000).contains(&settings.baud) {
            return Err(Refusal::NotPossible);
        }
        let pins = port.pins();
        self.open_bus(Part::Serial, if talks { &pins } else { &pins[1..] }, talks)?;
        self.bench.ports.insert(port, talks);
        Ok(())
    }
}

impl Serial for Tools<'_> {
    fn listen(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal> {
        self.open_port(port, settings, false)
    }

    fn open(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal> {
        self.open_port(port, settings, true)
    }

    fn write(&mut self, port: SerialPort, bytes: &[u8]) -> Result<usize, Refusal> {
        if self.bench.ports.get(&port) != Some(&true) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.bench.log(self.now, Act::Sends(Part::Serial, port.channel(), bytes.to_vec()));
        Ok(bytes.len())
    }

    fn close(&mut self, port: SerialPort) {
        self.bench.ports.remove(&port);
        self.bench.pins.retain(|pin, with| with.by != Part::Serial || !port.pins().contains(pin));
        if self.bench.ports.is_empty() {
            self.bench.drop(Part::Serial, self.now);
        }
    }
}

impl OneWire for Tools<'_> {
    fn open(&mut self, pin: Pin) -> Result<(), Refusal> {
        self.open_bus(Part::OneWire, &[pin], false)
    }

    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        self.ask_bus(Part::OneWire, write, read)
    }

    fn next(&mut self, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        self.check(Part::OneWire, Right::Pins, Nature::Listens)?;
        if self.bench.chips.is_empty() {
            return Err(Refusal::Missing(Missing::Chip));
        }
        let at = after.and_then(|after| self.bench.chips.iter().position(|chip| *chip == after));
        Ok(self.bench.chips.get(at.map_or(0, |at| at + 1)).copied())
    }
}

impl Power for Tools<'_> {
    fn turn_on(&mut self) -> Result<(), Refusal> {
        self.serve(Part::Power, Right::Pins, Nature::Powers, Does::Power, Act::TurnsPowerOn)
    }

    fn is_on(&mut self) -> bool {
        self.bench.has_power || self.bench.uses(Part::Power)
    }
}
