// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, BitShape, By, Drive, I2C_STEPS, I2c, I2cAddress, I2cStep, Lasts, Missing, Nature, News, ON_BUS, OneWire,
    PULSES, Parity, Part, Pin, Pins, Power, Pull, Refusal, Right, Serial, SerialPort, SerialSettings, Shift, Spi,
    SpiSettings, Which, WireChip, WireTalk,
    ibutton::{Chip, Rom, Speed},
    signal::{Level, Pulse},
};

use super::{Act, Does, Hears, Open, PinDoes, PinUse, Tools, length};

impl Tools<'_> {
    /// Whether this part can have the pin.
    pub(super) fn check_pin(&self, pin: Pin, part: Part) -> Result<(), Refusal> {
        match self.bench.pins.get(&pin) {
            Some(with) if with.by != part => Err(Refusal::InUse(By::App(with.by))),
            _ => Ok(()),
        }
    }

    pub(super) fn give(&mut self, pin: Pin, by: Part, does: PinDoes) {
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
            Some(PinDoes::Bus { .. } | PinDoes::Mirrors) | None => Err(Refusal::NotPossible),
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
        I2c::steps(self, I2cAddress::Short(address), &mut [I2cStep::Write(write), I2cStep::Read(read)])
    }

    fn steps(&mut self, address: I2cAddress, steps: &mut [I2cStep<'_>]) -> Result<(), Refusal> {
        let (mut written, mut read) = (0, 0);
        for step in &*steps {
            match step {
                I2cStep::Write(bytes) => written += bytes.len(),
                I2cStep::Read(into) => read += into.len(),
            }
        }
        let is_short = written <= ON_BUS && read <= ON_BUS && (1..=I2C_STEPS).contains(&steps.len());
        if !is_short || !address.is_possible() {
            return Err(Refusal::NotPossible);
        }
        let called = match address {
            I2cAddress::Short(address) => vec![address],
            // As it goes over the wires.
            I2cAddress::Long(address) => vec![0xF0 | (address >> 8 << 1) as u8, address as u8],
        };
        // What the chip hears between two answers.
        let mut said = called.clone();
        let mut rest = steps.iter_mut().peekable();
        while let Some(step) = rest.next() {
            let mut into = match step {
                I2cStep::Write(bytes) => {
                    said.extend(*bytes);
                    if rest.peek().is_none() {
                        self.ask_bus(Part::I2c, &said, &mut [])?;
                    }
                    continue;
                }
                I2cStep::Read(into) => vec![into],
            };
            while let Some(I2cStep::Read(more)) = rest.next_if(|step| matches!(step, I2cStep::Read(_))) {
                into.push(more);
            }
            let mut answer = vec![0; into.iter().map(|into| into.len()).sum()];
            self.ask_bus(Part::I2c, &said, &mut answer)?;
            into.into_iter().flat_map(|into| into.iter_mut()).zip(answer).for_each(|(into, byte)| *into = byte);
            said.clone_from(&called);
        }
        Ok(())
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

    fn open_port(&mut self, port: SerialPort, open: Open) -> Result<(), Refusal> {
        if !open.settings.is_possible(port) {
            return Err(Refusal::NotPossible);
        }
        let pins = pins_of(port, open);
        self.open_bus(Part::Serial, &pins, open.talks.then_some(Does::Drives))?;
        if let Some(before) = self.bench.ports.insert(port, open) {
            let before = pins_of(port, before);
            self.bench.pins.retain(|pin, with| with.by != Part::Serial || pins.contains(pin) || !before.contains(pin));
        }
        Ok(())
    }
}

fn pins_of(port: SerialPort, open: Open) -> Vec<Pin> {
    let mut pins = port.pins();
    if open.settings.is_swapped {
        pins.reverse();
    }
    let [talks, hears] = pins;
    let turns = open.settings.turns.map(|(pin, _)| pin);
    [open.talks.then_some(talks), open.hears.then_some(hears), turns].into_iter().flatten().collect()
}

impl Serial for Tools<'_> {
    fn listen(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal> {
        // Nobody else drives the chip of the line, and the app does not here.
        let settings = SerialSettings { turns: None, ..settings };
        self.open_port(port, Open { hears: true, talks: false, settings })
    }

    fn open(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal> {
        self.open_port(port, Open { hears: true, talks: true, settings })
    }

    fn talk(&mut self, port: SerialPort, settings: SerialSettings) -> Result<(), Refusal> {
        self.open_port(port, Open { hears: false, talks: true, settings })
    }

    fn write(&mut self, port: SerialPort, bytes: &[u8]) -> Result<usize, Refusal> {
        let Some(Open { settings, .. }) = self.bench.ports.get(&port).copied().filter(|open| open.talks) else {
            return Err(Refusal::NotAllowed(Ban::Key));
        };
        if bytes.is_empty() {
            return Ok(0);
        }
        let sent = News::Sent(Part::Serial, port.channel());
        // It goes after what is still on its way.
        let last = self.bench.later.iter().position(|(_, news)| *news == sent).map(|at| self.bench.later.remove(at).0);
        let begins = last.unwrap_or(self.now);
        // The start, and at least one stop.
        let bits = 2 + u64::from(settings.data.count()) + u64::from(settings.parity != Parity::None);
        let time = (bytes.len() as u64 * bits * 1000).div_ceil(settings.baud.into());
        self.bench.later.push((begins + time as u32, sent));
        self.bench.log(self.now, Act::Sends(Part::Serial, port.channel(), bytes.to_vec()));
        Ok(bytes.len())
    }

    fn close(&mut self, port: SerialPort) {
        let Some(open) = self.bench.ports.remove(&port) else { return };
        let pins = pins_of(port, open);
        self.bench.pins.retain(|pin, with| with.by != Part::Serial || !pins.contains(pin));
        self.bench.forget_sent();
        if !self.bench.ports.values().any(|open| open.talks) {
            self.bench.end(Part::Serial, self.now);
        }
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
        if write.len().max(read.len()) > ON_BUS {
            return Err(Refusal::NotPossible);
        }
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
        if how != WireTalk::default() {
            self.bench.log(self.now, Act::TalksOnWire(how));
        }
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
