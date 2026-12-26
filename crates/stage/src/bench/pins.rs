// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, BitShape, By, Drive, I2c, Lasts, Missing, Nature, News, OneWire, PULSES, Part, Pin, Pins, Power, Pull,
    Refusal, Right, Serial, SerialPort, SerialSettings, Shift, Spi, SpiSettings, Which, WireChip, WireTalk,
    ibutton::{Chip, Rom, Speed},
    signal::{Level, Pulse},
};

use super::{Act, Does, Hears, PinDoes, PinUse, Tools, length};

impl Tools<'_> {
    /// Whether this part can have the pin.
    fn check_pin(&self, pin: Pin, part: Part) -> Result<(), Refusal> {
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
        if self.bench.opposites.values().any(|other| *other == pin) {
            return Err(Refusal::NotPossible);
        }
        match self.bench.pins.get_mut(&pin) {
            Some(PinUse { by: Part::Pins, does: PinDoes::Drives(level) }) => Ok(level),
            _ => Err(Refusal::NotAllowed(Ban::Key)),
        }
    }

    /// The device has this bus, and drives it when it does something there.
    fn open_bus(&mut self, part: Part, pins: &[Pin], does: Option<Does>) -> Result<(), Refusal> {
        let nature = if does.is_some() { Nature::Serves } else { Nature::Listens };
        self.check(part, Right::Pins, nature)?;
        pins.iter().try_for_each(|pin| self.check_pin(*pin, part))?;
        match does {
            Some(does) => self.serve(part, Right::Pins, nature, does, Act::IsDevice(part))?,
            None => self.listen(part, Right::Pins, Hears::Bus)?,
        }
        pins.iter().for_each(|pin| self.give(*pin, part, PinDoes::Bus { is_driven: does.is_some() }));
        Ok(())
    }

    /// Asks what is on the bus. After its answer a bus is high.
    fn ask_bus(&mut self, part: Part, say: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        if self.bench.is_locked {
            return Err(Refusal::NotAllowed(Ban::Locked));
        }
        let Some(with) = self.bench.uses.get(&part) else { return Err(Refusal::NotAllowed(Ban::Key)) };
        // There the others do the asking.
        if with.listens == Some(Hears::Others) || with.begun.is_some_and(|begun| begun.does == Does::Own) {
            return Err(Refusal::NotPossible);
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

    fn listen(&mut self, pin: Pin, pull: Pull, _: u32) -> Result<(), Refusal> {
        self.look(pin, PinDoes::Hears(pull))
    }

    fn ask(&mut self, pin: Pin, low: u32, _: u32) -> Result<(), Refusal> {
        if low > 100_000 {
            return Err(Refusal::NotPossible);
        }
        self.look(pin, PinDoes::Hears(Pull::Up))?;
        self.bench.log(self.now, Act::Asks(pin, low));
        Ok(())
    }

    fn level(&mut self, pin: Pin) -> Result<Level, Refusal> {
        if let Some(first) = self.bench.opposites.iter().find(|(_, other)| **other == pin).map(|(first, _)| *first) {
            return self.level(first).map(|level| !level);
        }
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
        self.bench.opposites.retain(|first, other| *first != pin && *other != pin);
        Ok(())
    }

    fn set(&mut self, pin: Pin, level: Level) -> Result<(), Refusal> {
        *self.driven(pin)? = level;
        self.bench.log(self.now, Act::Sets(pin, level));
        Ok(())
    }

    fn oppose(&mut self, pin: Pin, other: Pin) -> Result<(), Refusal> {
        self.driven(pin)?;
        self.driven(other)?;
        if pin == other {
            return Err(Refusal::NotPossible);
        }
        self.bench.opposites.insert(pin, other);
        self.bench.log(self.now, Act::Opposes(pin, other));
        Ok(())
    }

    fn pulses(&mut self, pin: Pin, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal> {
        if pulses.len() > PULSES {
            return Err(Refusal::NotPossible);
        }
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
        let (fastest, is_even) = if pin == Pin::Tx { (64_000_000, duty == 500_000) } else { (32_000_000, true) };
        if !(pin.has_wave() && is_even && (1..=fastest).contains(&frequency) && duty <= 1_000_000) {
            return Err(Refusal::NotPossible);
        }
        let frequency = if pin == Pin::Tx { nearest_clock(frequency) } else { frequency };
        self.bench.log(self.now, Act::Wave(pin, frequency, duty));
        Ok(frequency)
    }

    fn sound(&mut self, pin: Pin) -> Result<(), Refusal> {
        self.driven(pin)?;
        if !matches!(pin, Pin::A7 | Pin::A4) {
            return Err(Refusal::NotPossible);
        }
        self.bench.log(self.now, Act::SoundOn(pin));
        Ok(())
    }

    fn shift(&mut self, clock: Pin, speed: u32, steps: &[Shift], read: &mut [u32]) -> Result<(), Refusal> {
        self.driven(clock)?;
        let written = steps.iter().flat_map(|step| step.write.into_iter().flatten());
        written.map(|(pin, _)| pin).try_for_each(|pin| self.driven(pin).map(|_| ()))?;
        steps.iter().filter_map(|step| step.read).try_for_each(|pin| self.check_pin(pin, Part::Pins))?;
        let reads = steps.iter().filter(|step| step.read.is_some()).count();
        if speed == 0 || read.len() < reads || !steps.iter().all(|step| (1..=32).contains(&step.beats)) {
            return Err(Refusal::NotPossible);
        }
        read.fill(u32::MAX);
        read.iter_mut().zip((self.bench.wires)(steps)).for_each(|(into, word)| *into = word);
        self.bench.log(self.now, Act::Shifts(clock, speed, steps.to_vec()));
        Ok(())
    }

    fn release(&mut self, pin: Pin) {
        if self.bench.pins.get(&pin).is_some_and(|with| with.by == Part::Pins) {
            self.bench.pins.remove(&pin);
            self.bench.part_opposites();
        }
    }
}

/// Those that the chip can put on a pin (MCO): the crystal of its clock, 64 MHz, and what its MSI oscillator has, each
/// divided by 1, 2, 4, 8 or 16.
fn nearest_clock(frequency: u32) -> u32 {
    const KILOHERTZ: [u32; 12] = [100, 200, 400, 800, 1000, 2000, 4000, 8000, 16_000, 24_000, 32_000, 48_000];
    let clocks = KILOHERTZ.iter().map(|kilohertz| kilohertz * 1000).chain([32_768, 64_000_000]);
    let all = clocks.flat_map(|clock| (0..5).map(move |half| clock >> half));
    all.min_by_key(|clock| clock.abs_diff(frequency)).unwrap_or(frequency)
}

impl I2c for Tools<'_> {
    fn open(&mut self, speed: u32) -> Result<(), Refusal> {
        if !(10_000..=1_000_000).contains(&speed) {
            return Err(Refusal::NotPossible);
        }
        self.open_bus(Part::I2c, &[Pin::C1, Pin::C0], None)
    }

    fn exchange(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        self.ask_bus(Part::I2c, &[&[address], write].concat(), read)
    }

    fn overhear(&mut self) -> Result<(), Refusal> {
        self.open_bus(Part::I2c, &[Pin::C1, Pin::C0], None)?;
        self.bench.uses.entry(Part::I2c).or_default().listens = Some(Hears::Others);
        Ok(())
    }
}

impl Spi for Tools<'_> {
    fn open(&mut self, settings: SpiSettings) -> Result<(), Refusal> {
        self.open_spi(settings, Does::Drives)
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

    fn follow(&mut self, settings: SpiSettings) -> Result<(), Refusal> {
        self.open_spi(settings, Does::Own)
    }

    fn reply(&mut self, bytes: &[u8]) -> Result<usize, Refusal> {
        if !self.bench.does(Part::Spi, Does::Own) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.bench.log(self.now, Act::Sends(Part::Spi, 0, bytes.to_vec()));
        Ok(bytes.len())
    }
}

impl Tools<'_> {
    fn open_spi(&mut self, settings: SpiSettings, does: Does) -> Result<(), Refusal> {
        if settings.speed == 0 || !(4..=16).contains(&settings.bits) {
            return Err(Refusal::NotPossible);
        }
        let pins: Vec<_> = [Pin::A7, Pin::A6, Pin::B3].into_iter().chain(settings.select).collect();
        self.open_bus(Part::Spi, &pins, Some(does))
    }

    fn open_port(&mut self, port: SerialPort, settings: SerialSettings, talks: bool) -> Result<(), Refusal> {
        if !(1..=4_000_000).contains(&settings.baud) {
            return Err(Refusal::NotPossible);
        }
        let mut pins = port.pins();
        if settings.is_swapped {
            pins.reverse();
        }
        self.open_bus(Part::Serial, if talks { &pins } else { &pins[1..] }, talks.then_some(Does::Drives))?;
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
        self.open_wire(pin, None)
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

    fn talk(&mut self, how: WireTalk, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        if how.pause > WireTalk::LONGEST_PAUSE {
            return Err(Refusal::NotPossible);
        }
        self.bench.log(self.now, Act::TalksOnWire(how));
        match self.ask_bus(Part::OneWire, write, read) {
            Err(Refusal::Missing(Missing::Chip)) if !how.has_reset => Ok(()),
            done => done,
        }
    }

    fn bit(&mut self, bit: bool, speed: Speed) -> Result<bool, Refusal> {
        self.bench.log(self.now, Act::Bit(bit, speed));
        let mut seen = [1];
        match self.ask_bus(Part::OneWire, &[bit.into()], &mut seen) {
            Ok(()) | Err(Refusal::Missing(Missing::Chip)) => Ok(bit && seen[0] & 1 == 1),
            Err(refusal) => Err(refusal),
        }
    }

    fn next_of(&mut self, which: Which, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        let first = OneWire::next(self, None)?;
        let after = after.filter(|after| self.bench.chips.contains(after));
        let is_wanted = |chip: &[u8; 8]| match which {
            Which::All => true,
            Which::Family(family) => chip[0] == family,
            Which::Alarmed => self.bench.alarmed.contains(chip),
        };
        let rest = self.bench.chips.iter().skip_while(|chip| **chip != after.or(first).unwrap_or_default());
        Ok(rest.skip(after.is_some().into()).copied().find(is_wanted))
    }

    fn be(&mut self, pin: Pin, chip: WireChip<'_>) -> Result<(), Refusal> {
        let WireChip { number, knows_overdrive, commands } = chip;
        let chip = Chip::new(Rom(number), knows_overdrive, commands).ok_or(Refusal::NotPossible)?;
        self.open_wire(pin, Some(chip))
    }

    fn answer(&mut self, code: u8, says: &[u8]) -> Result<(), Refusal> {
        let chip = self.bench.chip.as_mut().ok_or(Refusal::NotAllowed(Ban::Key))?;
        if !chip.say(code, says) {
            return Err(Refusal::NotPossible);
        }
        self.bench.log(self.now, Act::AnswersCommand(code, says.to_vec()));
        Ok(())
    }
}

impl Tools<'_> {
    /// Takes the place of what was on the wire before, once it is known that it can.
    fn open_wire(&mut self, pin: Pin, chip: Option<Chip>) -> Result<(), Refusal> {
        let nature = if chip.is_some() { Nature::Serves } else { Nature::Listens };
        self.check(Part::OneWire, Right::Pins, nature)?;
        self.check_pin(pin, Part::OneWire)?;
        self.bench.drop(Part::OneWire, self.now);
        self.open_bus(Part::OneWire, &[pin], chip.is_some().then_some(Does::Own))?;
        self.bench.chip = chip;
        Ok(())
    }
}

impl Power for Tools<'_> {
    fn turn_on(&mut self) -> Result<(), Refusal> {
        self.serve(Part::Power, Right::Pins, Nature::Powers, Does::Power, Act::TurnsPowerOn)
    }

    fn restart(&mut self, off: u32) -> Result<(), Refusal> {
        self.serve(Part::Power, Right::Pins, Nature::Powers, Does::Power, Act::RestartsPower(off))
    }

    fn is_on(&mut self) -> bool {
        self.bench.has_power || self.bench.uses(Part::Power)
    }
}
