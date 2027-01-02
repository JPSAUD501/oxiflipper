// SPDX-License-Identifier: GPL-3.0-only

//! The part that has the serial ports of the header: the adapter to USB, and the monitor.

use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, SerialOpen, SerialOpenFormat, SerialOpenLines, SerialOpenPort,
    SerialOpenResult, SerialReadResult, SerialWriteDirection, SerialWriteResult,
};
use oxiflipper_ui::Wrong;

use crate::{
    Current,
    monitor::{Answer, Monitor},
    options::{Format, Lines, Options, Port, Speed},
    part::{Asked, Lends, Tools, lasts},
    serial::Serial,
    tool::Tool,
    work::{Computer, Many, Raised, SerialLine, Talk, Until},
};

pub(crate) struct Uart;

impl Tools for Uart {
    const PART: u8 = 2;
    const SAVES: bool = false;

    fn tool(current: &Current) -> Option<&dyn Tool> {
        match current {
            Current::Serial(tool) => Some(tool),
            Current::Monitor(tool) => Some(tool),
            _ => None,
        }
    }

    fn tool_mut(current: &mut Current) -> Option<&mut dyn Tool> {
        match current {
            Current::Serial(tool) => Some(tool),
            Current::Monitor(tool) => Some(tool),
            _ => None,
        }
    }

    fn ask(request: &Request<'_>, options: &Options, _: bool, tool: &mut Current) -> Result<Until, Wrong> {
        Ok(match request {
            Request::SerialOpen(open) => {
                *tool = Current::Serial(Serial::with(adapter(open, options)?));
                lasts(open.for_ms)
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

    fn see(_: Operation, _: &mut Current, _: &Options, _: bool) -> Lends {
        Lends::Nothing
    }

    fn found<'a>(asked: &'a Asked, tool: &'a Current) -> JobFound<'a> {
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
