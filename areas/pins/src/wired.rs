// SPDX-License-Identifier: GPL-3.0-only

//! The part that has what a person wires to the pins: chips, an SFP module and a reader of doors. What is read there is
//! saved here, too.

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::{
    ChipsFindResult, ChipsRead, ChipsReadResult, ChipsWrite, ChipsWriteResult, DoorRead, DoorReadResult,
    DoorReadResultCheck, DoorReadResultWay, JobFound, Operation, ProblemCode, Request, SfpReadResult,
};
use oxiflipper_ui::{Decimal, Wrong};

use crate::{
    Current,
    chips::{ADDRESSES, Chips},
    door::{Door, Way},
    options::Options,
    part::{Asked, Lends, Tools},
    sfp::Sfp,
    tool::Tool,
    work::{ChipPart, Register, Until},
};

/// What is wired to the pins.
pub(crate) struct Wired;

impl Tools for Wired {
    const PART: u8 = 1;
    const SAVES: bool = true;

    fn tool(current: &Current) -> Option<&dyn Tool> {
        match current {
            Current::Chips(tool) => Some(tool),
            Current::Sfp(tool) => Some(tool),
            Current::Door(tool) => Some(tool),
            _ => None,
        }
    }

    fn tool_mut(current: &mut Current) -> Option<&mut dyn Tool> {
        match current {
            Current::Chips(tool) => Some(tool),
            Current::Sfp(tool) => Some(tool),
            Current::Door(tool) => Some(tool),
            _ => None,
        }
    }

    fn ask(request: &Request<'_>, _: &Options, _: bool, tool: &mut Current) -> Result<Until, Wrong> {
        Ok(match request {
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
            _ => return Err(ProblemCode::Unsupported.into()),
        })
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
