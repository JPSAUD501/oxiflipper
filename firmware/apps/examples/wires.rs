// SPDX-License-Identifier: GPL-3.0-only

//! An app that does with the pins what a line of words says, and shows what came of it. It gets the line as the name of a
//! file, and does it with OK. It is for `firmware/examples/wires_test.rs`, and uses only what any app can.

#![no_std]
#![no_main]

use core::{fmt::Write, iter::repeat, str::SplitAsciiWhitespace};

use oxiflipper_design::{Content, Icon, Line, Message, Picture, Text, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, Answer, App, BitShape, Both, Change, DataBits, Drive, Group, Hardware, I2cAddress, I2cStep, Language, Lasts,
    News, Origin, Parity, Part, Pin, Pull, Refusal, Right, Rights, Scene, SerialPort, SerialSettings, Shift, SpiMode,
    SpiSettings, Stops, With,
    signal::{Level, Pulse},
};

app!(Wires, stack: 16384);

struct Wires {
    line: Line,
    said: Text<900>,
    heard: Text<900>,
    /// The number of the last chip on one wire.
    chip: Option<[u8; 8]>,
}

impl App for Wires {
    const ABOUT: About = About {
        id: "wires",
        name: Both { english: "Wires", portuguese: "Fios" },
        purpose: Both { english: "Uses every pin", portuguese: "Usa todos os pinos" },
        group: Group::Tools,
        folder: "wires",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Pins);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self { line: Line::default(), said: Text::default(), heard: Text::default(), chip: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message = Message {
            picture: Picture::Icon(Icon::Pins),
            heading: self.heard.as_str(),
            body: self.said.as_str(),
            progress: None,
        };
        show(&View::new(*Self::ABOUT.name.of(language), Content::Message(message)));
    }

    fn answered(&mut self, answer: Answer<'_>, _: &mut With<'_>) -> Change {
        if let Answer::File(line) = answer {
            self.line = line.clone();
            (self.said, self.heard) = (Text::default(), Text::default());
        }
        Change::Returned
    }

    fn touch(&mut self, _: Touch, _: bool, with: &mut With<'_>) -> Change {
        self.said = Text::default();
        _ = match self.act(with.hardware) {
            Some(Ok(())) => write!(self.said, "ok"),
            Some(Err(why)) => write!(self.said, "no: {why:?}"),
            None => write!(self.said, "what?"),
        };
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, _: &mut With<'_>) -> Change {
        let to = &mut self.heard;
        _ = match news {
            News::Ended(part, ending) => write!(to, "Ended({part:?}, {ending:?}) "),
            News::Lost(part, why) => write!(to, "Lost({part:?}, {why:?}) "),
            News::Broken(part, channel) => write!(to, "Broken({part:?}, {channel}) "),
            News::Bytes(_, channel, bytes) => {
                _ = write!(to, "{channel}:");
                hex(to, bytes);
                write!(to, " ")
            }
            News::Pause(channel) => write!(to, "{channel}:pause "),
            News::Sent(_, channel) => write!(to, "{channel}:sent "),
            News::Flawed(channel, flaw) => write!(to, "{channel}:{flaw:?} "),
            News::Pin(pin, level, _) => write!(to, "{}:{level:?} ", pin.name()),
            News::PinPulses(pin, pulses) => {
                _ = write!(to, "{}:", pin.name());
                for pulse in pulses {
                    let level = if pulse.level() == Level::High { '+' } else { '-' };
                    _ = write!(to, "{level}{}", pulse.length());
                }
                write!(to, " ")
            }
            News::PinSilence(pin) => write!(to, "{}:silence ", pin.name()),
            News::PulsesOver(pin) => write!(to, "{}:over ", pin.name()),
            News::OnBus(heard) => heard.iter().try_for_each(|heard| write!(to, "{heard:?} ")),
            News::Samples(samples) => write!(to, "{samples:?} "),
            _ => Ok(()),
        };
        Change::Progress
    }
}

type Words<'a> = SplitAsciiWhitespace<'a>;

fn number<T: core::str::FromStr>(words: &mut Words<'_>) -> Option<T> {
    words.next()?.parse().ok()
}

fn pin(words: &mut Words<'_>) -> Option<Pin> {
    named(words.next()?)
}

fn named(name: &str) -> Option<Pin> {
    Pin::ALL.into_iter().find(|pin| pin.name() == name)
}

fn level(words: &mut Words<'_>) -> Option<Level> {
    match words.next()? {
        "high" => Some(Level::High),
        "low" => Some(Level::Low),
        _ => None,
    }
}

fn pull(words: &mut Words<'_>) -> Option<Pull> {
    match words.next()? {
        "up" => Some(Pull::Up),
        "down" => Some(Pull::Down),
        "none" => Some(Pull::None),
        _ => None,
    }
}

fn lasts(words: &mut Words<'_>) -> Option<Lasts> {
    match words.next()? {
        "once" => Some(Lasts::Once),
        "held" => Some(Lasts::WhileHeld),
        "stopped" => Some(Lasts::UntilStopped),
        times => times.parse().ok().map(Lasts::Times),
    }
}

fn port(words: &mut Words<'_>) -> Option<SerialPort> {
    match words.next()? {
        "main" => Some(SerialPort::Main),
        "second" => Some(SerialPort::Second),
        _ => None,
    }
}

fn part(words: &mut Words<'_>) -> Option<Part> {
    let name = words.next()?;
    let parts = [
        ("pins", Part::Pins),
        ("i2c", Part::I2c),
        ("spi", Part::Spi),
        ("serial", Part::Serial),
        ("wire", Part::OneWire),
        ("power", Part::Power),
    ];
    parts.into_iter().find_map(|(other, part)| (other == name).then_some(part))
}

/// Two digits for each byte, and as many as there is room for.
fn bytes<'r>(text: &str, room: &'r mut [u8]) -> Option<&'r mut [u8]> {
    let mut count = 0;
    for (place, digits) in room.iter_mut().zip(text.as_bytes().chunks(2)) {
        *place = u8::from_str_radix(str::from_utf8(digits).ok()?, 16).ok()?;
        count += 1;
    }
    room.get_mut(..count)
}

fn hex(to: &mut impl Write, bytes: &[u8]) {
    for byte in bytes {
        _ = write!(to, "{byte:02x}");
    }
}

/// 115200 8N1, with the pin that says who talks or without.
fn settings(words: &mut Words<'_>) -> Option<SerialSettings> {
    let mut settings = SerialSettings::new(number(words)?);
    let form = words.next()?.as_bytes();
    settings.data = match form.first()? {
        b'6' => DataBits::Six,
        b'7' => DataBits::Seven,
        b'9' => DataBits::Nine,
        _ => DataBits::Eight,
    };
    settings.parity = match form.get(1)? {
        b'E' => Parity::Even,
        b'O' => Parity::Odd,
        _ => Parity::None,
    };
    settings.stops = if form.get(2)? == &b'2' { Stops::Two } else { Stops::One };
    for word in words {
        match word {
            "swapped" => settings.is_swapped = true,
            word => settings.turns = Some((named(word)?, Level::High)),
        }
    }
    Some(settings)
}

impl Wires {
    /// None is that the line does not say anything that it knows.
    fn act(&mut self, hardware: &mut dyn Hardware) -> Option<Result<(), Refusal>> {
        let line = self.line.clone();
        let mut words = line.as_str().split_ascii_whitespace();
        let words = &mut words;
        Some(match words.next()? {
            "stop" => {
                hardware.stop(part(words)?);
                Ok(())
            }
            what @ ("i2c" | "talk" | "overhear") => return self.on_i2c(what, words, hardware),
            what @ ("spi" | "swap" | "exchange" | "long" | "follow") => return self.on_spi(what, words, hardware),
            what @ ("serial" | "write" | "close") => return Some(self.on_serial(what, words, hardware)?),
            "wire" => hardware.one_wire().open(pin(words)?),
            "on-wire" => {
                let (mut write, mut read) = ([0; 64], [0; 64]);
                let write = bytes(words.next()?, &mut write)?;
                let read = read.get_mut(..number(words)?)?;
                let done = hardware.one_wire().exchange(write, read);
                self.show_read(done, read)
            }
            what @ ("first" | "next") => {
                let after = self.chip.filter(|_| what == "next");
                hardware.one_wire().next(after).map(|chip| {
                    self.chip = chip;
                    match chip {
                        Some(number) => hex(&mut self.said, &number),
                        None => _ = write!(self.said, "none"),
                    }
                    _ = write!(self.said, " ");
                })
            }
            "on" => hardware.power().turn_on(),
            "restart" => hardware.power().restart(number(words)?),
            "is-on" => {
                _ = write!(self.said, "{} ", hardware.power().is_on());
                Ok(())
            }
            what => return self.on_pins(what, words, hardware),
        })
    }

    fn show_read(&mut self, done: Result<(), Refusal>, read: &[u8]) -> Result<(), Refusal> {
        if done.is_ok() {
            hex(&mut self.said, read);
            _ = write!(self.said, " ");
        }
        done
    }

    fn on_pins(
        &mut self,
        what: &str,
        words: &mut Words<'_>,
        hardware: &mut dyn Hardware,
    ) -> Option<Result<(), Refusal>> {
        let pins = hardware.pins();
        if what == "sample" {
            let rate = number(words)?;
            let mut all = [Pin::A7; 8];
            let mut count = 0;
            for (place, name) in all.iter_mut().zip(words) {
                *place = named(name)?;
                count += 1;
            }
            return Some(pins.sample(&all[..count], rate));
        }
        let pin = pin(words)?;
        Some(match what {
            "watch" => pins.watch(pin, pull(words)?),
            "listen" => pins.listen(pin, pull(words)?, number(words)?),
            "ask" => pins.ask(pin, number(words)?, number(words)?),
            "level" => pins.level(pin).map(|level| _ = write!(self.said, "{level:?} ")),
            "volts" => pins.millivolts(pin).map(|volts| _ = write!(self.said, "{volts} mV ")),
            "drive" => {
                let level = level(words)?;
                let how = if words.next() == Some("open") { Drive::OpenDrain(pull(words)?) } else { Drive::Both };
                pins.drive(pin, how, level)
            }
            "set" => pins.set(pin, level(words)?),
            "oppose" => pins.oppose(pin, named(words.next()?)?),
            // High first, and each as long as it says.
            "pulses" => {
                let lasts = lasts(words)?;
                let mut pulses = [Pulse::low(0); 32];
                let mut count = 0;
                for (place, length) in pulses.iter_mut().zip(words) {
                    let level = if count % 2 == 0 { Level::High } else { Level::Low };
                    *place = Pulse::new(level, length.parse().ok()?);
                    count += 1;
                }
                pins.pulses(pin, &pulses[..count], lasts)
            }
            // So many, all of them as long.
            "many" => {
                let (count, length): (usize, u32) = (number(words)?, number(words)?);
                let mut pulses = [Pulse::high(length); 2_049];
                pulses.iter_mut().skip(1).step_by(2).for_each(|pulse| *pulse = Pulse::low(length));
                pins.pulses(pin, pulses.get(..count)?, lasts(words)?)
            }
            // The same byte so many times.
            "bits" => {
                let (count, byte): (usize, u8) = (number(words)?, number(words)?);
                let mut bytes = [0; 1024];
                bytes.iter_mut().zip(repeat(byte)).for_each(|(place, byte)| *place = byte);
                pins.bits(pin, BitShape::LAMPS, bytes.get(..count)?)
            }
            "wave" => pins.wave(pin, number(words)?, number(words)?).map(|hertz| _ = write!(self.said, "{hertz} Hz ")),
            "sound" => pins.sound(pin),
            // From here on "w A7 8 0x5a" and "r A6 32", in any order.
            "shift" => {
                let speed = number(words)?;
                let mut steps = [Shift::default(); 32];
                let mut count = 0;
                while let Some(way) = words.next() {
                    let pin = named(words.next()?)?;
                    let step = steps.get_mut(count)?;
                    step.beats = number(words)?;
                    match way {
                        "w" => step.write[0] = Some((pin, u32::from_str_radix(words.next()?, 16).ok()?)),
                        _ => step.read = Some(pin),
                    }
                    count += 1;
                }
                let mut read = [0; 32];
                let steps = &steps[..count];
                pins.shift(pin, speed, steps, &mut read).map(|()| {
                    for word in &read[..steps.iter().filter(|step| step.read.is_some()).count()] {
                        _ = write!(self.said, "{word:08x} ");
                    }
                })
            }
            "release" => {
                pins.release(pin);
                Ok(())
            }
            _ => return None,
        })
    }

    fn on_i2c(
        &mut self,
        what: &str,
        words: &mut Words<'_>,
        hardware: &mut dyn Hardware,
    ) -> Option<Result<(), Refusal>> {
        let i2c = hardware.i2c();
        Some(match what {
            "i2c" => i2c.open(number(words)?),
            "overhear" => i2c.overhear(),
            // The address, and then "w0500" and "r2" as often as it wants. One of three digits has 10 bits.
            _ => {
                let address = words.next()?;
                let number = u16::from_str_radix(address, 16).ok()?;
                let address = if address.len() > 2 {
                    I2cAddress::Long(number)
                } else {
                    I2cAddress::Short(number.try_into().ok()?)
                };
                let (mut write, mut read) = ([0; 64], [0; 512]);
                let mut steps = [const { I2cStep::Write(&[]) }; 9];
                let mut count = 0;
                {
                    let (mut write, mut read) = (&mut write[..], &mut read[..]);
                    for word in words {
                        let step = steps.get_mut(count)?;
                        *step = if let Some(length) = word.strip_prefix('r') {
                            let (into, rest) = read.split_at_mut_checked(length.parse().ok()?)?;
                            read = rest;
                            I2cStep::Read(into)
                        } else {
                            let text = word.strip_prefix('w')?;
                            let (mine, rest) = write.split_at_mut_checked(text.len() / 2)?;
                            write = rest;
                            I2cStep::Write(bytes(text, mine)?)
                        };
                        count += 1;
                    }
                }
                let done = i2c.steps(address, &mut steps[..count]);
                if done.is_ok() {
                    for step in &steps[..count] {
                        if let I2cStep::Read(read) = step {
                            hex(&mut self.said, read);
                            _ = write!(self.said, " ");
                        }
                    }
                }
                done
            }
        })
    }

    fn on_spi(
        &mut self,
        what: &str,
        words: &mut Words<'_>,
        hardware: &mut dyn Hardware,
    ) -> Option<Result<(), Refusal>> {
        let spi = hardware.spi();
        Some(match what {
            "spi" | "follow" => {
                let mut settings = SpiSettings::new(number(words)?, SpiMode::Mode0);
                settings.bits = number(words)?;
                settings.select = words.next().map(|name| named(name)).unwrap_or(settings.select);
                if what == "spi" { spi.open(settings) } else { spi.follow(settings) }
            }
            "swap" => {
                let mut room = [0; 64];
                let bytes = bytes(words.next()?, &mut room)?;
                let done = spi.transfer(bytes);
                self.show_read(done, bytes)
            }
            "exchange" => {
                let (mut write, mut read) = ([0; 64], [0; 64]);
                let write = bytes(words.next()?, &mut write)?;
                let read = read.get_mut(..number(words)?)?;
                let done = spi.exchange(write, read);
                self.show_read(done, read)
            }
            // A command of one byte, and then the version of a CC1101 again and again, in one go. It takes three pieces, and
            // the first two end between a command and its answer.
            _ => {
                let mut bytes = [0; 1201];
                bytes[0] = 0x3D;
                bytes[1..].iter_mut().step_by(2).for_each(|byte| *byte = 0xF1);
                let done = spi.transfer(&mut bytes);
                let right = bytes[2..].iter().step_by(2).filter(|byte| **byte == 0x14).count();
                _ = write!(self.said, "{right} of 600 ");
                done
            }
        })
    }

    fn on_serial(
        &mut self,
        what: &str,
        words: &mut Words<'_>,
        hardware: &mut dyn Hardware,
    ) -> Option<Result<(), Refusal>> {
        let serial = hardware.serial();
        Some(match what {
            "serial" => {
                let how = words.next()?;
                let (port, settings) = (port(words)?, settings(words)?);
                match how {
                    "listen" => serial.listen(port, settings),
                    "talk" => serial.talk(port, settings),
                    _ => serial.open(port, settings),
                }
            }
            // A text, or a number of bytes that count up.
            "write" => {
                let port = port(words)?;
                let text = words.next()?;
                let mut many = [0; 1024];
                let bytes = match text.parse::<usize>() {
                    Ok(count) => {
                        many.iter_mut().zip(0_u8..=255).for_each(|(place, byte)| *place = byte);
                        for at in 256..many.len() {
                            many[at] = many[at - 256];
                        }
                        many.get(..count)?
                    }
                    Err(_) => text.as_bytes(),
                };
                serial.write(port, bytes).map(|count| _ = write!(self.said, "{count} "))
            }
            _ => {
                serial.close(port(words)?);
                Ok(())
            }
        })
    }
}
