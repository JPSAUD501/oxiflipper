// SPDX-License-Identifier: GPL-3.0-only

//! The part that has what a person wires to the pins: the adapter from serial to USB, the serial monitor, chips, an SFP
//! module and a reader of doors. What is read there is saved here, too.

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::{
    ChipsFindResult, ChipsRead, ChipsReadResult, ChipsWrite, ChipsWriteResult, DoorRead, DoorReadResult,
    DoorReadResultCheck, DoorReadResultWay, JobFound, Operation, ProblemCode, Request, SerialOpen, SerialOpenFormat,
    SerialOpenLines, SerialOpenPort, SerialOpenResult, SerialReadResult, SerialWriteDirection, SerialWriteResult,
    SfpReadResult,
};
use oxiflipper_ui::{Decimal, Wrong};

use crate::{
    Current,
    chips::{ADDRESSES, Chips},
    door::{Door, Way},
    monitor::{Answer, Monitor},
    options::{Format, Lines, Options, Port, Speed},
    part::{Asked, Lends, Tools, lasts},
    serial::Serial,
    sfp::Sfp,
    tool::Tool,
    work::{ChipPart, Computer, Many, Raised, Register, SerialLine, Talk, Until},
};

/// What is wired to the pins.
pub(crate) struct Wired;

impl Tools for Wired {
    const PART: u8 = 1;
    const SAVES: bool = true;

    fn tool(current: &Current) -> Option<&dyn Tool> {
        match current {
            Current::Serial(tool) => Some(tool),
            Current::Monitor(tool) => Some(tool),
            Current::Chips(tool) => Some(tool),
            Current::Sfp(tool) => Some(tool),
            Current::Door(tool) => Some(tool),
            _ => None,
        }
    }

    fn tool_mut(current: &mut Current) -> Option<&mut dyn Tool> {
        match current {
            Current::Serial(tool) => Some(tool),
            Current::Monitor(tool) => Some(tool),
            Current::Chips(tool) => Some(tool),
            Current::Sfp(tool) => Some(tool),
            Current::Door(tool) => Some(tool),
            _ => None,
        }
    }

    fn ask(request: &Request<'_>, options: &Options, _: bool, tool: &mut Current) -> Result<Until, Wrong> {
        Ok(match request {
            Request::SerialOpen(open) => {
                *tool = Current::Serial(Serial::with(adapter(open, options)?));
                lasts(open.for_ms)
            }
            Request::ChipsFind => {
                *tool = Current::Chips(Chips::new());
                Until::Once
            }
            Request::ChipsRead(ChipsRead { address, register, register_bytes, count }) => {
                let count =
                    u16::try_from(*count).ok().filter(|count| *count <= 256).ok_or(Wrong::value("count"))?.max(1);
                let from = self::register(*register, *register_bytes)?;
                let part = ChipPart { address: self::address(*address)?, from, count };
                *tool = Current::Chips(Chips::reading(part));
                Until::Once
            }
            Request::ChipsWrite(ChipsWrite { address, register, register_bytes, data }) => {
                if data.is_empty() || data.len() > 256 {
                    return Err(Wrong::value("data"));
                }
                let at = self::register(*register, *register_bytes)?;
                *tool = Current::Chips(Chips::writing(self::address(*address)?, at, data));
                Until::Once
            }
            Request::SfpRead => {
                *tool = Current::Sfp(Sfp::new());
                Until::Once
            }
            Request::DoorRead(DoorRead { count }) => {
                let count = u8::try_from(*count).ok().filter(|count| *count <= 16).ok_or(Wrong::value("count"))?;
                *tool = Current::Door(Door::new());
                Until::Found(count.max(1))
            }
            Request::SerialWrite(write) => {
                let (says, count) = Many::new(write.data);
                let steps = steps(write.steps).ok_or(Wrong::value("steps"))?;
                let lines = lines(write.lines, port(write.port))?;
                // Nobody would see what the lines do when they go nowhere.
                if lines == Lines::None && !write.steps.is_empty() {
                    return Err(Wrong::value("lines"));
                }
                if count != write.data.len() {
                    return Err(Wrong::value("data"));
                }
                let sends_high = match write.direction {
                    SerialWriteDirection::None => None,
                    SerialWriteDirection::SendsLow => Some(false),
                    SerialWriteDirection::SendsHigh => Some(true),
                };
                let line = line(write.port, write.speed, write.format, options)?;
                let line = SerialLine { sends_high, lines: lines.pins(), inverts: write.is_inverted, ..line };
                let talk = Talk { line, steps, says, waits: Some(write.for_ms), quiet: some(write.quiet_ms) };
                if !talk.is_sending() {
                    return Err(ProblemCode::Invalid.into());
                }
                *tool = Current::Monitor(Monitor::talking(&talk));
                Until::Stopped
            }
            Request::SerialRead(read) => {
                let line = line(read.port, read.speed, read.format, options)?;
                let (says, _) = Many::new(&[]);
                let (waits, quiet) = (some(read.for_ms), some(read.quiet_ms));
                let talk = Talk { line, steps: Default::default(), says, waits, quiet };
                *tool = Current::Monitor(Monitor::talking(&talk));
                Until::Stopped
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        })
    }

    fn takes(request: &Request<'_>, tool: &mut Current) -> Option<Result<(), ProblemCode>> {
        match (request, tool) {
            (Request::SerialPass(pass), Current::Serial(serial)) => Some(serial.say(pass.data)),
            _ => None,
        }
    }

    fn see(operation: Operation, tool: &mut Current, _: &Options, _: bool) -> Lends {
        match (operation, tool) {
            (Operation::ChipsFind, Current::Chips(chips)) => {
                let mut words = Text::default();
                for (at, address) in chips.addresses().take(64).enumerate() {
                    let space = if at == 0 { "" } else { " " };
                    let _ = write!(words, "{space}{address:02X}");
                }
                Lends::Words(words)
            }
            (Operation::SfpRead, Current::Sfp(sfp)) => {
                sfp.say_facts();
                let measured = sfp.module.as_ref().and_then(|module| module.measured(Decimal::POINT.0));
                Lends::Words(measured.map_or(Text::default(), |[warmth, volts, current, out, back]| {
                    let (warmth, volts, current) = (warmth.as_str(), volts.as_str(), current.as_str());
                    Text::from_format(format_args!(
                        "{warmth}, {volts}, {current}, out {}, in {}",
                        out.as_str(),
                        back.as_str()
                    ))
                }))
            }
            (Operation::DoorRead, Current::Door(door)) => {
                door.say_all();
                Lends::Words(door.codes().last().map_or(Text::default(), |code| Text::of(code.hex().as_str())))
            }
            _ => Lends::Nothing,
        }
    }

    fn found<'a>(asked: &'a Asked, tool: &'a Current) -> JobFound<'a> {
        let words = if let Lends::Words(words) = &asked.lends { words.as_str() } else { "" };
        match (asked.operation, tool) {
            (Operation::SerialOpen, Current::Serial(serial)) => {
                let (passed, is_open) = (serial.passed(), matches!(serial.computer(), Computer::Open(_)));
                let (to_pin, from_pin, lost) = (passed.to_pin, passed.from_pin, passed.lost);
                JobFound::SerialOpen(SerialOpenResult { to_pin, from_pin, lost, is_open })
            }
            (Operation::SerialWrite, Current::Monitor(monitor)) => {
                let (Answer { data, broken, lost }, written) = (monitor.answer(), monitor.said() as u32);
                JobFound::SerialWrite(SerialWriteResult { written, data, broken, lost })
            }
            (Operation::SerialRead, Current::Monitor(monitor)) => {
                let Answer { data, broken, lost } = monitor.answer();
                JobFound::SerialRead(SerialReadResult { data, broken, lost })
            }
            (Operation::ChipsFind, Current::Chips(chips)) => {
                let count = chips.addresses().count() as u32;
                JobFound::ChipsFind(ChipsFindResult { count, addresses: words, lines_are_low: chips.is_low })
            }
            (Operation::ChipsRead, Current::Chips(chips)) => chips.chip().map_or(JobFound::Unknown, |chip| {
                JobFound::ChipsRead(ChipsReadResult { data: chip.read(), maybe: chip.models() })
            }),
            (Operation::ChipsWrite, Current::Chips(chips)) => {
                let written = chips.chip().map_or(0, |chip| chip.written() as u32);
                JobFound::ChipsWrite(ChipsWriteResult { written })
            }
            (Operation::SfpRead, Current::Sfp(sfp)) => sfp.module.as_ref().map_or(JobFound::Unknown, |module| {
                JobFound::SfpRead(SfpReadResult {
                    maker: module.maker(),
                    part: module.part(),
                    serial_number: module.serial_number(),
                    made_on: module.made_on(),
                    connector: module.connector().0,
                    is_right: module.is_right(),
                    measured: words,
                    raw: module.id(),
                    facts: sfp.facts.as_str(),
                })
            }),
            (Operation::DoorRead, Current::Door(door)) => door.codes().last().map_or(JobFound::Unknown, |code| {
                let card = code.card();
                JobFound::DoorRead(DoorReadResult {
                    code: words,
                    bits: code.bits.into(),
                    way: match code.way {
                        Way::Wiegand => DoorReadResultWay::Wiegand,
                        Way::Dallas => DoorReadResultWay::Dallas,
                    },
                    check: match code.is_right() {
                        None => DoorReadResultCheck::None,
                        Some(true) => DoorReadResultCheck::Right,
                        Some(false) => DoorReadResultCheck::Wrong,
                    },
                    facility: card.map_or(0, |card| card.facility.into()),
                    card: card.map_or(0, |card| card.number),
                    all: door.all.as_str(),
                })
            }),
            _ => JobFound::Unknown,
        }
    }
}

fn some(milliseconds: u32) -> Option<u32> {
    (milliseconds != 0).then_some(milliseconds)
}

fn speed(speed: u32) -> Result<Speed, Wrong> {
    let speed = i32::try_from(speed).ok().filter(|speed| (100..=4_000_000).contains(speed));
    speed.map(Speed::near).ok_or(Wrong::value("speed"))
}

const fn port(port: SerialOpenPort) -> Port {
    match port {
        SerialOpenPort::Pins1314 => Port::First,
        SerialOpenPort::Pins1516 => Port::Second,
    }
}

const fn format(format: SerialOpenFormat) -> Format {
    match format {
        SerialOpenFormat::Computer => Format::Computer,
        SerialOpenFormat::F8n1 => Format::N81,
        SerialOpenFormat::F8e1 => Format::E81,
        SerialOpenFormat::F8o1 => Format::O81,
        SerialOpenFormat::F7e1 => Format::E71,
        SerialOpenFormat::F7o1 => Format::O71,
        SerialOpenFormat::F8n2 => Format::N82,
    }
}

/// What the program leaves out is as the person has it in the serial monitor.
fn line(port: SerialOpenPort, speed: u32, format: SerialOpenFormat, options: &Options) -> Result<SerialLine, Wrong> {
    let theirs = options.line();
    let format = self::format(format).bytes().unwrap_or(theirs.format);
    let speed = if speed == 0 { theirs.speed } else { self::speed(speed)?.get().unsigned_abs() };
    Ok(SerialLine { uart: self::port(port).into(), speed, format, ..theirs })
}

fn lines(lines: SerialOpenLines, port: Port) -> Result<Lines, Wrong> {
    let lines = match lines {
        SerialOpenLines::None => Lines::None,
        SerialOpenLines::Pins23 => Lines::A7A6,
        SerialOpenLines::Pins67 => Lines::B2C3,
        SerialOpenLines::Pins1615 => Lines::C0C1,
    };
    (lines.beside(port) == lines).then_some(lines).ok_or(Wrong::value("lines"))
}

/// `R100 D50 -0`.
fn steps(words: &str) -> Option<[Option<Raised>; Talk::STEPS]> {
    let mut steps = [None; Talk::STEPS];
    let mut places = steps.iter_mut();
    for word in words.split_ascii_whitespace() {
        let (raised, ms) = word.split_at_checked(word.find(|letter: char| letter.is_ascii_digit())?)?;
        let (rts, dtr) = match raised {
            "-" => (false, false),
            "R" => (true, false),
            "D" => (false, true),
            "RD" | "DR" => (true, true),
            _ => return None,
        };
        let ms = ms.parse().ok().filter(|ms| *ms <= 10_000)?;
        *places.next()? = Some(Raised { rts, dtr, ms });
    }
    Some(steps)
}

/// What the program leaves out is as the person has it.
fn adapter(open: &SerialOpen, options: &Options) -> Result<Options, Wrong> {
    let mut options = options.clone();
    options.serial_follows = open.speed == 0;
    if open.speed != 0 {
        options.serial_speed = speed(open.speed)?;
    }
    options.serial_pins = port(open.port);
    options.serial_format = format(open.format);
    options.serial_lines = lines(open.lines, options.serial_pins)?;
    Ok(options)
}

/// The others are kept for what is no chip.
fn address(address: u32) -> Result<u8, Wrong> {
    u8::try_from(address).ok().filter(|address| ADDRESSES.contains(address)).ok_or(Wrong::value("address"))
}

fn register(number: u32, bytes: u32) -> Result<Register, Wrong> {
    match bytes {
        0 => Some(Register::None),
        1 => u8::try_from(number).ok().map(Register::Byte),
        2 => u16::try_from(number).ok().map(Register::Word),
        _ => return Err(Wrong::value("register_bytes")),
    }
    .ok_or(Wrong::value("register"))
}
