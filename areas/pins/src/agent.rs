// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks of the header by name. Each thing opens the screen where a person does the same.

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::{
    ChipsFindResult, ChipsRead, ChipsReadResult, ChipsWrite, ChipsWriteResult, DoorReadResult, DoorReadResultCheck,
    DoorReadResultWay, JobFound, ModulesLookResult, ModulesLookResultListens, Operation, PinsLookResult,
    PinsLookResultDoes, PinsLookResultHole, PinsPowerResult, PinsPowerResultFault, PinsSet, PinsSetResult, PinsWatch,
    PinsWatchPull, PinsWatchResult, ProblemCode, Request, SerialOpen, SerialOpenFormat, SerialOpenLines,
    SerialOpenPort, SerialOpenResult, SfpReadResult,
};

use crate::{
    Current,
    chips::{ADDRESSES, Chips},
    control::{Control, HERTZ},
    door::{Door, Way},
    home::Home,
    list::Header,
    modules::Modules,
    options::{Format, Lines, Listen, Options, Port, Speed},
    serial::Serial,
    sfp::Sfp,
    work::{ChipPart, Computer, Drive, Fault, Few, Input, Pin, PinSet, Pull, Register, Supply, Until, Use, Wave},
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
];

/// What a program asked for last, and what of the answer no screen has in the shape that the program gets.
pub(crate) struct Asked {
    operation: Operation,
    lends: Lends,
}

enum Lends {
    Nothing,
    Holes([PinsLookResultHole; 18]),
    Words(Text<192>),
    Listens(ModulesLookResultListens),
}

/// The screen for it, and when its work is over.
pub(crate) fn open(request: &Request<'_>, options: &Options) -> Result<(Current, Until), ProblemCode> {
    let lasts = |for_ms| if for_ms == 0 { Until::Stopped } else { Until::After(for_ms) };
    Ok(match request {
        Request::PinsLook => (Current::Header(Header::first()), Until::Once),
        Request::PinsSet(set) => (Current::Control(Control::driving(drives(set)?)), lasts(set.for_ms)),
        Request::PinsPower(power) => (Current::Home(Home::turning(power.is_on)), Until::Stopped),
        Request::PinsWatch(PinsWatch { pin, pull, for_ms }) => {
            let pin = numbered(*pin).ok_or(ProblemCode::Invalid)?;
            let pull = match pull {
                PinsWatchPull::None => Pull::None,
                PinsWatchPull::Up => Pull::Up,
                PinsWatchPull::Down => Pull::Down,
            };
            let until = if *for_ms == 0 { Until::Once } else { Until::After(*for_ms) };
            (Current::Control(Control::watching(Input { pin, pull })), until)
        }
        Request::SerialOpen(open) => (Current::Serial(Serial::with(adapter(open, options)?)), lasts(open.for_ms)),
        Request::ChipsFind => (Current::Chips(Chips::new()), Until::Once),
        Request::ChipsRead(ChipsRead { address, register, register_bytes, count }) => {
            let count = u16::try_from(*count).ok().filter(|count| *count <= 256).ok_or(ProblemCode::Invalid)?.max(1);
            let from = self::register(*register, *register_bytes)?;
            let part = ChipPart { address: self::address(*address)?, from, count };
            (Current::Chips(Chips::reading(part)), Until::Once)
        }
        Request::ChipsWrite(ChipsWrite { address, register, register_bytes, data }) => {
            let (bytes, count) = Few::new(data);
            if count == 0 || count != data.len() {
                return Err(ProblemCode::Invalid);
            }
            let at = self::register(*register, *register_bytes)?;
            (Current::Chips(Chips::writing(self::address(*address)?, at, bytes)), Until::Once)
        }
        Request::SfpRead => (Current::Sfp(Sfp::new()), Until::Once),
        Request::DoorRead => (Current::Door(Door::new()), Until::Once),
        Request::ModulesLook => (Current::Modules(Modules::new()), Until::Once),
        _ => return Err(ProblemCode::Unsupported),
    })
}

/// One that is free for anybody. The others can break the device.
fn numbered(number: u32) -> Option<Pin> {
    Pin::numbered(number).filter(|pin| !pin.is_reserved())
}

/// Pins by their numbers. Each is there once.
fn pins(numbers: &str) -> Option<PinSet> {
    numbers.split_ascii_whitespace().try_fold(0, |pins, number| {
        let pin = numbered(number.parse().ok()?)?.bit();
        (pins & pin == 0).then_some(pins | pin)
    })
}

fn drives(set: &PinsSet<'_>) -> Result<Drive, ProblemCode> {
    let pins = |numbers| pins(numbers).ok_or(ProblemCode::Invalid);
    let (high, low) = (pins(set.high)?, pins(set.low)?);
    let pulse = if set.pulse == 0 { 50 } else { set.pulse };
    let wave = match set.wave {
        0 => None,
        number => {
            let pin = Pin::numbered(number).filter(|pin| pin.makes_waves());
            let pulse = u8::try_from(pulse).ok().filter(|pulse| (1..=99).contains(pulse));
            let (Some(pin), Some(pulse), true) = (pin, pulse, HERTZ.contains(&set.hertz)) else {
                return Err(ProblemCode::Invalid);
            };
            Some(Wave { pin, hertz: set.hertz, pulse })
        }
    };
    let waves = wave.map_or(0, |wave| wave.pin.bit());
    let drive = Drive { high, low, wave, reads: None };
    // One pin cannot do two things.
    let is_right = high & low == 0 && (high | low) & waves == 0 && drive.is_driving();
    is_right.then_some(drive).ok_or(ProblemCode::Invalid)
}

/// What the program leaves out is as the person has it.
fn adapter(open: &SerialOpen, options: &Options) -> Result<Options, ProblemCode> {
    let mut options = options.clone();
    options.serial_follows = open.speed == 0;
    if open.speed != 0 {
        let speed = i32::try_from(open.speed).ok().filter(|speed| (100..=4_000_000).contains(speed));
        options.serial_speed = Speed::near(speed.ok_or(ProblemCode::Invalid)?);
    }
    options.serial_pins = match open.port {
        SerialOpenPort::Pins1314 => Port::First,
        SerialOpenPort::Pins1516 => Port::Second,
    };
    options.serial_format = match open.format {
        SerialOpenFormat::Computer => Format::Computer,
        SerialOpenFormat::F8n1 => Format::N81,
        SerialOpenFormat::F8e1 => Format::E81,
        SerialOpenFormat::F8o1 => Format::O81,
        SerialOpenFormat::F7e1 => Format::E71,
        SerialOpenFormat::F7o1 => Format::O71,
        SerialOpenFormat::F8n2 => Format::N82,
    };
    let lines = match open.lines {
        SerialOpenLines::None => Lines::None,
        SerialOpenLines::Pins23 => Lines::A7A6,
        SerialOpenLines::Pins67 => Lines::B2C3,
        SerialOpenLines::Pins1615 => Lines::C0C1,
    };
    options.serial_lines = lines;
    (lines.beside(options.serial_pins) == lines).then_some(options).ok_or(ProblemCode::Invalid)
}

/// The others are kept for what is no chip.
fn address(address: u32) -> Result<u8, ProblemCode> {
    u8::try_from(address).ok().filter(|address| ADDRESSES.contains(address)).ok_or(ProblemCode::Invalid)
}

fn register(number: u32, bytes: u32) -> Result<Register, ProblemCode> {
    match bytes {
        0 => Some(Register::None),
        1 => u8::try_from(number).ok().map(Register::Byte),
        2 => u16::try_from(number).ok().map(Register::Word),
        _ => None,
    }
    .ok_or(ProblemCode::Invalid)
}

impl Asked {
    pub fn new(operation: Operation) -> Self {
        Self { operation, lends: Lends::Nothing }
    }

    /// Puts what the tool has in the shape that the program gets, while the work goes on.
    pub fn see(&mut self, tool: &Current, options: &Options) {
        self.lends = match (self.operation, tool) {
            (Operation::PinsLook, Current::Header(header)) => Lends::Holes(core::array::from_fn(|at| {
                let does = does(header.look.uses.get(at).copied().unwrap_or_default());
                PinsLookResultHole { number: at as u32 + 1, does }
            })),
            (Operation::ChipsFind, Current::Chips(chips)) => {
                let mut words = Text::default();
                for (at, address) in chips.addresses().take(64).enumerate() {
                    let space = if at == 0 { "" } else { " " };
                    let _ = write!(words, "{space}{address:02X}");
                }
                Lends::Words(words)
            }
            (Operation::SfpRead, Current::Sfp(sfp)) => {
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
            (Operation::PinsLook, Current::Header(header)) => JobFound::PinsLook(PinsLookResult {
                holes: if let Lends::Holes(holes) = &self.lends { holes } else { &[] },
                last_fault: fault(header.look.supply),
            }),
            (Operation::PinsSet, Current::Control(control)) => {
                JobFound::PinsSet(PinsSetResult { shorted: control.shorted().map_or(0, |pin| pin.number().into()) })
            }
            (Operation::PinsPower, Current::Home(home)) => {
                let supply = home.supply();
                JobFound::PinsPower(PinsPowerResult { is_on: supply == Supply::On, fault: fault(supply) })
            }
            (Operation::PinsWatch, Current::Control(control)) => {
                JobFound::PinsWatch(control.reading().map_or(PinsWatchResult::default(), |reading| PinsWatchResult {
                    is_high: reading.is_high,
                    changes: reading.changes,
                    millivolts: reading.volts.map_or(0, |hundredths| u32::from(hundredths) * 10),
                }))
            }
            (Operation::SerialOpen, Current::Serial(serial)) => {
                let (passed, is_open) = (serial.passed(), matches!(serial.computer(), Computer::Open(_)));
                let (to_pin, from_pin, lost) = (passed.to_pin, passed.from_pin, passed.lost);
                JobFound::SerialOpen(SerialOpenResult { to_pin, from_pin, lost, is_open })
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
                })
            }),
            (Operation::ModulesLook, Current::Modules(modules)) => JobFound::ModulesLook(ModulesLookResult {
                is_connected: modules.is_connected == Some(true),
                listens: if let Lends::Listens(listens) = self.lends { listens } else { Default::default() },
            }),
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
        Supply::Off | Supply::On => PinsPowerResultFault::None,
        Supply::Failed(Fault::TooMuchCurrent) => PinsPowerResultFault::TooMuchCurrent,
        Supply::Failed(Fault::BatteryLow) => PinsPowerResultFault::BatteryLow,
        Supply::Failed(Fault::Charging) => PinsPowerResultFault::Charging,
    }
}
