// SPDX-License-Identifier: GPL-3.0-only

//! The part that has the pins themselves: the first list, what each pin does and what goes through it, 5 V, and the modules
//! that plug in there.

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::{
    JobFound, ModulesLookResult, ModulesLookResultEnd, ModulesLookResultListens, Operation, PinsLookResult,
    PinsLookResultDoes, PinsLookResultHole, PinsPowerRail, PinsPowerResult, PinsPowerResultFault, PinsSet,
    PinsSetResult, PinsWatch, PinsWatchPull, PinsWatchResult, ProblemCode, Request,
};
use oxiflipper_ui::Wrong;

use crate::{
    Current,
    control::{Control, HERTZ},
    header::HOLES,
    home::Home,
    list::{Header, places},
    modules::Modules,
    options::{Listen, Options},
    part::{Asked, Lends, Tools, lasts},
    tool::Tool,
    work::{Drive, Fault, Input, ModuleEnd, Pin, PinSet, Pull, Supply, Until, Use, Wave},
};

/// The pins themselves.
pub(crate) struct Own;

impl Tools for Own {
    const PART: u8 = 0;
    const SAVES: bool = false;

    fn tool(current: &Current) -> Option<&dyn Tool> {
        match current {
            Current::Home(tool) => Some(tool),
            Current::Header(tool) => Some(tool),
            Current::Control(tool) => Some(tool),
            Current::Modules(tool) => Some(tool),
            _ => None,
        }
    }

    fn tool_mut(current: &mut Current) -> Option<&mut dyn Tool> {
        match current {
            Current::Home(tool) => Some(tool),
            Current::Header(tool) => Some(tool),
            Current::Control(tool) => Some(tool),
            Current::Modules(tool) => Some(tool),
            _ => None,
        }
    }

    fn ask(request: &Request<'_>, _: &Options, is_debug: bool, tool: &mut Current) -> Result<Until, Wrong> {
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
            Request::ModulesLook => {
                *tool = Current::Modules(Modules::new());
                Until::Once
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        })
    }

    fn see(operation: Operation, tool: &mut Current, options: &Options, is_debug: bool) -> Lends {
        match (operation, tool) {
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
            (Operation::ModulesLook, Current::Modules(_)) => Lends::Listens(match options.modules_listen {
                Listen::First => ModulesLookResultListens::Pins1314,
                Listen::Second => ModulesLookResultListens::Pins1516,
                Listen::Off => ModulesLookResultListens::Off,
            }),
            _ => Lends::Nothing,
        }
    }

    fn found<'a>(asked: &'a Asked, tool: &'a Current) -> JobFound<'a> {
        match (asked.operation, tool) {
            (Operation::PinsLook, Current::Header(header)) => {
                let (count, names) = match &asked.lends {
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
            (Operation::ModulesLook, Current::Modules(modules)) => {
                let now = modules.now.unwrap_or_default();
                JobFound::ModulesLook(ModulesLookResult {
                    is_connected: now.connected.is_some(),
                    listens: if let Lends::Listens(listens) = asked.lends { listens } else { Default::default() },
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
