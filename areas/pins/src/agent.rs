// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks of the header by name. Each thing opens the screen where a person does the same.

use core::fmt::Write as _;
use oxiflipper_ui::Stays;

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::{
    ChipsFindResult, ChipsRead, ChipsReadResult, ChipsWrite, ChipsWriteResult, DoorRead, DoorReadResult,
    DoorReadResultCheck, DoorReadResultWay, JobFound, ModulesLookResult, ModulesLookResultEnd,
    ModulesLookResultListens, Operation, PinsLookResult, PinsLookResultDoes, PinsLookResultHole, PinsPowerRail,
    PinsPowerResult, PinsPowerResultFault, PinsSet, PinsSetResult, PinsWatch, PinsWatchPull, PinsWatchResult,
    ProblemCode, Request, SerialOpen, SerialOpenFormat, SerialOpenLines, SerialOpenPort, SerialOpenResult,
    SerialReadResult, SerialWriteDirection, SerialWriteResult, SfpReadResult,
};
use oxiflipper_ui::Wrong;

use crate::{
    Current,
    chips::{ADDRESSES, Chips},
    control::{Control, HERTZ},
    door::{Door, Way},
    header::HOLES,
    home::Home,
    list::{Header, places},
    modules::Modules,
    monitor::{Answer, Monitor},
    options::{Format, Lines, Listen, Options, Port, Speed},
    serial::Serial,
    sfp::Sfp,
    work::{
        ChipPart, Computer, Drive, Fault, Input, Many, ModuleEnd, Pin, PinSet, Pull, Raised, Register, SerialLine,
        Supply, Talk, Until, Use, Wave,
    },
};

pub(crate) const OPERATIONS: &[Operation] = &[
    Operation::PinsLook,
    Operation::PinsSet,
    Operation::PinsPower,
    Operation::PinsWatch,
    Operation::SerialOpen,
    Operation::ChipsFind,
    Operation::ChipsRead,
    Operation::ChipsWrite,
    Operation::SfpRead,
    Operation::DoorRead,
    Operation::ModulesLook,
    Operation::SerialWrite,
    Operation::SerialRead,
];

/// What a program asked for last, and what of the answer no screen has in the shape that the program gets.
#[derive(Stays)]
pub(crate) struct Asked {
    operation: Operation,
    lends: Lends,
}

#[derive(Stays)]
enum Lends {
    Nothing,
    /// So many of those that the header has, and what each is called.
    Holes(usize, Text<224>),
    Words(Text<192>),
    Listens(ModulesLookResultListens),
}

/// Puts the screen for it in place of this tool, and says when its work is over. Only debug mode has what can break the
/// device.
pub(crate) fn open(
    request: &Request<'_>,
    options: &Options,
    is_debug: bool,
    tool: &mut Current,
) -> Result<Until, Wrong> {
    let lasts = |for_ms| if for_ms == 0 { Until::Stopped } else { Until::After(for_ms) };
    Ok(match request {
        Request::PinsLook => {
            *tool = Current::Header(Header::first());
            Until::Once
        }
        Request::PinsSet(set) => {
            *tool = Current::Control(Control::driving(drives(set, is_debug)?));
            lasts(set.for_ms)
        }
        Request::PinsPower(power) => {
            *tool = match power.rail {
                PinsPowerRail::FiveVolts => Current::Home(Home::turning(power.is_on)),
                PinsPowerRail::ThreeVolts if is_debug => Current::Header(Header::turning(power.is_on)),
                PinsPowerRail::ThreeVolts => return Err(Wrong::value("rail")),
            };
            Until::Stopped
        }
        Request::PinsWatch(PinsWatch { pin, pull, for_ms }) => {
            let pin = numbered(*pin, is_debug).ok_or(Wrong::value("pin"))?;
            let pull = match pull {
                PinsWatchPull::None => Pull::None,
                PinsWatchPull::Up => Pull::Up,
                PinsWatchPull::Down => Pull::Down,
            };
            let until = if *for_ms == 0 { Until::Once } else { Until::After(*for_ms) };
            *tool = Current::Control(Control::watching(Input { pin, pull, times: *for_ms != 0 }));
            until
        }
        Request::SerialOpen(open) => {
            *tool = Current::Serial(Serial::with(adapter(open, options)?));
            lasts(open.for_ms)
        }
        Request::ChipsFind => {
            *tool = Current::Chips(Chips::new());
            Until::Once
        }
        Request::ChipsRead(ChipsRead { address, register, register_bytes, count }) => {
            let count = u16::try_from(*count).ok().filter(|count| *count <= 256).ok_or(Wrong::value("count"))?.max(1);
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
        Request::ModulesLook => {
            *tool = Current::Modules(Modules::new());
            Until::Once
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
                return Err(Wrong::value("data"));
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

fn some(milliseconds: u32) -> Option<u32> {
    (milliseconds != 0).then_some(milliseconds)
}

fn numbered(number: u32, is_debug: bool) -> Option<Pin> {
    Pin::numbered(number).filter(|pin| is_debug || !pin.is_reserved())
}

/// Pins by their numbers. Each is there once.
fn pins(numbers: &str, is_debug: bool) -> Option<PinSet> {
    numbers.split_ascii_whitespace().try_fold(0, |pins, number| {
        let pin = numbered(number.parse().ok()?, is_debug)?.bit();
        (pins & pin == 0).then_some(pins | pin)
    })
}

fn drives(set: &PinsSet<'_>, is_debug: bool) -> Result<Drive, Wrong> {
    let pins = |numbers, field| pins(numbers, is_debug).ok_or(Wrong::value(field));
    let (high, low) = (pins(set.high, "high")?, pins(set.low, "low")?);
    let pulse = if set.pulse == 0 { 50 } else { set.pulse };
    let wave = match set.wave {
        0 => None,
        number => {
            let pin = Pin::numbered(number).filter(|pin| pin.makes_waves()).ok_or(Wrong::value("wave"))?;
            let pulse = u8::try_from(pulse).ok().filter(|pulse| (1..=99).contains(pulse));
            let pulse = pulse.ok_or(Wrong::value("pulse"))?;
            if !HERTZ.contains(&set.hertz) {
                return Err(Wrong::value("hertz"));
            }
            Some(Wave { pin, hertz: set.hertz, pulse })
        }
    };
    let waves = wave.map_or(0, |wave| wave.pin.bit());
    let drive = Drive { high, low, wave, reads: None };
    // One pin cannot do two things.
    if high & low != 0 {
        return Err(Wrong::value("low"));
    }
    if (high | low) & waves != 0 {
        return Err(Wrong::value("wave"));
    }
    drive.is_driving().then_some(drive).ok_or(Wrong::value("high"))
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

impl Asked {
    pub fn new(operation: Operation) -> Self {
        Self { operation, lends: Lends::Nothing }
    }

    /// Puts what the tool has in the shape that the program gets, while the work goes on.
    pub fn see(&mut self, tool: &mut Current, options: &Options, is_debug: bool) {
        self.lends = match (self.operation, tool) {
            (Operation::PinsLook, Current::Header(header)) => {
                let uses = header.look.uses;
                let mut names = Text::default();
                for (at, hole) in HOLES[..places(is_debug)].iter().enumerate() {
                    let _ = write!(names, "{}{}", if at == 0 { "" } else { ", " }, at + 1);
                    for name in [hole.letters, hole.chip].into_iter().filter(|name| !name.is_empty()) {
                        let _ = write!(names, " {name}");
                    }
                }
                for (at, place) in header.holes.iter_mut().enumerate() {
                    let number = at as u32 + 1;
                    let pin = numbered(number, is_debug);
                    *place = PinsLookResultHole {
                        number,
                        does: does(uses.get(at).copied().unwrap_or_default()),
                        can_control: pin.is_some(),
                        can_measure: pin.is_some_and(Pin::measures),
                        can_make_a_wave: pin.is_some_and(Pin::makes_waves),
                    };
                }
                Lends::Holes(places(is_debug), names)
            }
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
                let measured = sfp.module.as_ref().and_then(|module| module.measured());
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
            (Operation::ModulesLook, Current::Modules(_)) => Lends::Listens(match options.modules_listen {
                Listen::First => ModulesLookResultListens::Pins1314,
                Listen::Second => ModulesLookResultListens::Pins1516,
                Listen::Off => ModulesLookResultListens::Off,
            }),
            _ => Lends::Nothing,
        };
    }

    /// The answer. There is none when the person went to another tool meanwhile.
    pub fn found<'a>(&'a self, tool: &'a Current) -> JobFound<'a> {
        let words = if let Lends::Words(words) = &self.lends { words.as_str() } else { "" };
        match (self.operation, tool) {
            (Operation::PinsLook, Current::Header(header)) => {
                let (count, names) = match &self.lends {
                    Lends::Holes(count, names) => (*count, names.as_str()),
                    _ => (0, ""),
                };
                JobFound::PinsLook(PinsLookResult {
                    holes: header.holes.get(..count).unwrap_or_default(),
                    last_fault: fault(header.look.supply),
                    used_by: header.look.user.as_ref().map_or("", |user| user.as_str()),
                    names,
                })
            }
            (Operation::PinsSet, Current::Control(control)) => {
                JobFound::PinsSet(PinsSetResult { shorted: control.shorted().map_or(0, |pin| pin.number().into()) })
            }
            (Operation::PinsPower, Current::Home(home)) => {
                let supply = home.supply();
                let millivolts = home.volts.map_or(0, |hundredths| u32::from(hundredths) * 10);
                JobFound::PinsPower(PinsPowerResult { is_on: supply == Supply::On, fault: fault(supply), millivolts })
            }
            (Operation::PinsPower, Current::Header(header)) => {
                JobFound::PinsPower(PinsPowerResult { is_on: header.has_low_rail(), ..PinsPowerResult::default() })
            }
            (Operation::PinsWatch, Current::Control(control)) => {
                JobFound::PinsWatch(control.reading().map_or(PinsWatchResult::default(), |reading| PinsWatchResult {
                    is_high: reading.is_high,
                    changes: reading.changes,
                    millivolts: reading.volts.map_or(0, |hundredths| u32::from(hundredths) * 10),
                    stays: control.stays(),
                }))
            }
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
            (Operation::ModulesLook, Current::Modules(modules)) => {
                let now = modules.now.unwrap_or_default();
                JobFound::ModulesLook(ModulesLookResult {
                    is_connected: now.connected.is_some(),
                    listens: if let Lends::Listens(listens) = self.lends { listens } else { Default::default() },
                    speed: now.connected.map_or(0, |one| one.speed),
                    connected_for_s: now.connected.map_or(0, |one| one.seconds),
                    last_end: match now.last_end {
                        None => ModulesLookResultEnd::None,
                        Some(ModuleEnd::Quiet) => ModulesLookResultEnd::Quiet,
                        Some(ModuleEnd::Garbled) => ModulesLookResultEnd::Garbled,
                        Some(ModuleEnd::LetGo) => ModulesLookResultEnd::LetGo,
                        Some(ModuleEnd::NoPower(_)) => ModulesLookResultEnd::NoPower,
                    },
                    last_fault: match now.last_end {
                        Some(ModuleEnd::NoPower(why)) => fault(Supply::Failed(why)),
                        _ => PinsPowerResultFault::None,
                    },
                })
            }
            _ => JobFound::Unknown,
        }
    }
}

const fn does(now: Use) -> PinsLookResultDoes {
    match now {
        Use::Unknown => PinsLookResultDoes::Unknown,
        Use::Free => PinsLookResultDoes::Free,
        Use::High => PinsLookResultDoes::High,
        Use::Low => PinsLookResultDoes::Low,
        Use::Wave => PinsLookResultDoes::Wave,
        Use::InUse => PinsLookResultDoes::InUse,
        Use::On => PinsLookResultDoes::PowerOn,
        Use::Off => PinsLookResultDoes::PowerOff,
        Use::Ground => PinsLookResultDoes::Ground,
    }
}

const fn fault(supply: Supply) -> PinsPowerResultFault {
    match supply {
        Supply::Off | Supply::Comes | Supply::On => PinsPowerResultFault::None,
        Supply::Failed(Fault::TooMuchCurrent) => PinsPowerResultFault::TooMuchCurrent,
        Supply::Failed(Fault::BatteryLow) => PinsPowerResultFault::BatteryLow,
        Supply::Failed(Fault::Charging) => PinsPowerResultFault::Charging,
    }
}
