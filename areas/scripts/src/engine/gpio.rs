// SPDX-License-Identifier: GPL-3.0-only

//! The pins one at a time: the module `gpio`.
//!
//! The pins themselves are a script's only while its job runs. What it made of each is kept here, so a script that goes on
//! after a pause finds them as they were.

use core::future::poll_fn;

use oxiflipper_ports::{Drives, Pin, PinSet, Pull};
use oxiflipper_script::{Choice, Fault, Object, OneOf, Text, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Halt, Job, Needs, State, Which, given, taken};
use super::life::{Reply, Source, What};
use super::things::things;
use crate::work::Refusal;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Get,
    Init,
    Write,
    Read,
    Measure,
    Interrupt,
    HasWave,
    Wave,
    IsWave,
    StopWave,
}

things! {
    Does, Which::Gpio.first();
    Gpio {
        "get": Does::Get,
    }
    Pin {
        "init": Does::Init,
        "write": Does::Write,
        "read": Does::Read,
        "readAnalog": Does::Measure,
        "interrupt": Does::Interrupt,
        "isPwmSupported": Does::HasWave,
        "pwmWrite": Does::Wave,
        "isPwmRunning": Does::IsWave,
        "pwmStop": Does::StopWave,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    In,
    Out,
}

impl Choice for Direction {
    const CHOICES: &'static [(&'static str, Self)] = &[("in", Self::In), ("out", Self::Out)];
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Out {
    Push,
    /// It only pulls down.
    Open,
}

impl Choice for Out {
    const CHOICES: &'static [(&'static str, Self)] = &[("push_pull", Self::Push), ("open_drain", Self::Open)];
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum In {
    Analog,
    Digital,
    Interrupt,
}

impl Choice for In {
    const CHOICES: &'static [(&'static str, Self)] = &[
        ("analog", Self::Analog),
        ("plain_digital", Self::Digital),
        ("interrupt", Self::Interrupt),
        ("event", Self::Interrupt),
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    Rising,
    Falling,
    Both,
}

impl Choice for Edge {
    const CHOICES: &'static [(&'static str, Self)] =
        &[("rising", Self::Rising), ("falling", Self::Falling), ("both", Self::Both)];
}

#[derive(Clone, Copy)]
struct Pulled(Pull);

impl Choice for Pulled {
    const CHOICES: &'static [(&'static str, Self)] = &[("up", Self(Pull::Up)), ("down", Self(Pull::Down))];
}

/// What the script made of a pin.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    None,
    Out(Out, Pull),
    /// With the edge that counts, for one that is watched.
    In(Pull, Option<Edge>),
}

#[derive(Clone, Copy)]
struct Place {
    mode: Mode,
    /// What was written last, which can be before it is an output.
    is_high: bool,
    wave: Option<(u32, u8)>,
    /// The script has its contract.
    is_watched: bool,
    /// The changes that were counted.
    seen: u32,
    /// The levels that it went to and that the script did not hear of: how many, and the last one.
    news: (u32, bool),
}

pub struct Gpio {
    places: [Place; Pin::ALL.len()],
    /// The pins that this job has.
    taken: PinSet,
    /// It asked for those that the script had before a pause.
    has_asked: bool,
}

impl Default for Gpio {
    fn default() -> Self {
        /// The script did nothing with it.
        const LEFT: Place =
            Place { mode: Mode::None, is_high: false, wave: None, is_watched: false, seen: 0, news: (0, false) };
        Self { places: [LEFT; _], taken: 0, has_asked: false }
    }
}

/// How often it looks at the pins that a script listens to, in milliseconds. The driver counts what happens in between.
const LOOKS: u64 = 10;
/// The most changes between two looks that a script hears of.
const MOST: u32 = 8;
/// How long a voltage may take, in milliseconds.
const PATIENCE: u64 = 100;
const HERTZ: core::ops::RangeInclusive<u32> = 1..=200_000;
/// Two of the pins are also those of I2C and of a serial port, so they are not taken before the script wants them.
const SHARED: PinSet = Pin::C1.bit() | Pin::C0.bit();

fn all() -> PinSet {
    Pin::ALL.into_iter().fold(0, |set, pin| set | pin.bit())
}

impl State for Gpio {
    fn is_idle(&self) -> bool {
        self.used() == 0
    }
}

impl Device for Gpio {
    fn module(&mut self, _: &str, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::Gpio.id().into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        job: &mut Option<Job>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let does = called.does(find)?;
        if does == Does::Get {
            let pin = asked(values)?;
            return Ok(values.new_handle(Thing::Pin.id(), pin as u32)?.into());
        }
        let at = values.this(Thing::Pin.id())? as usize;
        let (Some(place), Some(pin)) = (self.places.get_mut(at), Pin::ALL.get(at).copied()) else {
            return Err(Refusal::WrongPin.fault());
        };
        let value = match does {
            Does::Get => Value::UNDEFINED,
            Does::Init => {
                (place.mode, place.wave) = (mode(values)?, None);
                self.reach(values, ports, pin)?;
                self.apply(ports, pin);
                Value::UNDEFINED
            }
            Does::Write => {
                place.is_high = values.argument(0)?;
                if matches!(place.mode, Mode::Out(..)) && place.wave.is_none() {
                    self.reach(values, ports, pin)?;
                    self.apply(ports, pin);
                }
                Value::UNDEFINED
            }
            Does::Read => {
                self.reach(values, ports, pin)?;
                Value::bool(given!(ports.drivers, pins).map_err(Refusal::fault)?.is_high(pin))
            }
            Does::Measure => {
                if !pin.measures() {
                    return Err(Refusal::WrongPin.fault());
                }
                self.reach(values, ports, pin)?;
                *job = Some(Job::Gpio(pin));
                return Ok(Reply::Later);
            }
            Does::Interrupt => {
                place.is_watched = true;
                Source { of: Which::Gpio, at: at as u8 }.give(values)?
            }
            Does::HasWave => Value::bool(pin.makes_waves()),
            Does::Wave => {
                let (hertz, pulse): (u32, u32) = (values.argument(0)?, values.argument(1)?);
                if !pin.makes_waves() {
                    return Err(Refusal::WrongPin.fault());
                }
                if !HERTZ.contains(&hertz) {
                    return Err(Fault::BadArgument(0));
                }
                let pulse = u8::try_from(pulse).ok().filter(|pulse| *pulse <= 100).ok_or(Fault::BadArgument(1))?;
                place.wave = Some((hertz, pulse));
                self.reach(values, ports, pin)?;
                self.apply(ports, pin);
                Value::UNDEFINED
            }
            Does::IsWave => Value::bool(place.wave.is_some()),
            Does::StopWave => {
                if place.wave.take().is_some() {
                    self.reach(values, ports, pin)?;
                    self.apply(ports, pin);
                }
                Value::UNDEFINED
            }
        };
        Ok(Reply::Value(value))
    }

    fn happened(&mut self) -> Option<(u8, What)> {
        let (place, at) = self.places.iter_mut().zip(0..).find(|(place, _)| place.news.0 > 0)?;
        let (count, last) = &mut place.news;
        *count -= 1;
        // Where both count they take turns, and end with the one that it is at.
        let is_other = matches!(place.mode, Mode::In(_, Some(Edge::Both))) && !count.is_multiple_of(2);
        Some((at, What::Truth(*last != is_other)))
    }

    fn passes(&mut self, now: u64, _: Option<&mut Job>, ports: &mut Ports<'_>) -> Option<u64> {
        let used = self.used();
        if used != 0 && self.taken == 0 && !core::mem::replace(&mut self.has_asked, true) {
            // It was paused. What somebody else has by now, the next function says.
            _ = self.take(ports, used);
        }
        let pins = given!(ports.drivers, pins).ok().filter(|_| self.taken != 0)?;
        let mut is_watching = false;
        for (place, pin) in self.places.iter_mut().zip(Pin::ALL) {
            let Mode::In(_, Some(edge)) = place.mode else { continue };
            let (changes, is_high) = (pins.changes(pin), pins.is_high(pin));
            let new = changes.wrapping_sub(core::mem::replace(&mut place.seen, changes)).min(MOST);
            if !place.is_watched || place.wave.is_some() {
                continue;
            }
            is_watching = true;
            // Every other change is a rise, and the last one led to where it is now.
            place.news = match edge {
                Edge::Both => (new, is_high),
                Edge::Rising => ((new + u32::from(is_high)) / 2, true),
                Edge::Falling => ((new + u32::from(!is_high)) / 2, false),
            };
        }
        is_watching.then_some(now + LOOKS)
    }

    fn needs(&self, _: &Job, _: Option<&dyn Values>) -> Option<Needs> {
        Some(Needs { room: (64, 1), is_long: false })
    }

    fn does(&mut self, values: &mut dyn Values, job: &mut Job, ports: &mut Ports<'_>) -> Result<Option<Value>, Halt> {
        let Job::Gpio(pin) = *job else { return Err(Refusal::Later.into()) };
        let pins = given!(ports.drivers, pins)?;
        let end = ports.clock.now() + PATIENCE;
        loop {
            if let Some(volts) = ports.here.wait(poll_fn(|cx| pins.poll_volts(cx, pin)))? {
                return Ok(Some(values.new_number(f64::from(volts) * 10.0)?));
            }
            if ports.clock.now() >= end {
                return Err(Refusal::InUse.into());
            }
            ports.here.wait(ports.clock.sleep(1))?;
        }
    }

    fn rests(&mut self, ports: &mut Ports<'_>) {
        self.lets_go(ports);
        self.has_asked = false;
    }
}

impl Gpio {
    /// The pins that the script made something of.
    fn used(&self) -> PinSet {
        let used = self.places.iter().zip(Pin::ALL).filter(|(one, _)| one.mode != Mode::None || one.wave.is_some());
        used.fold(0, |set, (_, pin)| set | pin.bit())
    }

    /// Has this pin, and says who has it when that is somebody else.
    fn reach(&mut self, values: &mut dyn Values, ports: &mut Ports<'_>, pin: Pin) -> Result<(), Fault> {
        let lost = given!(ports.drivers, pins).map_err(Refusal::fault)?.lost();
        if let Some(by) = lost.filter(|_| self.taken != 0) {
            self.lets_go(ports);
            return Err(taken(values, &by));
        }
        if self.taken & pin.bit() != 0 {
            return Ok(());
        }
        let wanted = self.taken | self.used() | pin.bit() | (all() & !SHARED);
        self.take(ports, wanted).map_err(|by| taken(values, &by))
    }

    /// The driver lets go of all of them when it takes others, so each is made again what it was.
    fn take(&mut self, ports: &mut Ports<'_>, wanted: PinSet) -> Result<(), oxiflipper_ports::Taken> {
        self.lets_go(ports);
        let Ok(pins) = given!(ports.drivers, pins) else { return Ok(()) };
        pins.take(wanted, false)?;
        self.taken = wanted;
        for pin in Pin::ALL {
            self.apply(ports, pin);
        }
        Ok(())
    }

    fn lets_go(&mut self, ports: &mut Ports<'_>) {
        if core::mem::take(&mut self.taken) != 0
            && let Ok(pins) = given!(ports.drivers, pins)
        {
            pins.rest();
        }
    }

    fn apply(&mut self, ports: &mut Ports<'_>, pin: Pin) {
        if self.taken & pin.bit() == 0 {
            return;
        }
        let (Some(place), Ok(pins)) = (self.places.get_mut(pin as usize), given!(ports.drivers, pins)) else { return };
        place.seen = 0;
        if let Some((hertz, pulse)) = place.wave {
            return pins.drive(pin, Drives::Wave { hertz, pulse });
        }
        match place.mode {
            Mode::Out(Out::Push, _) if place.is_high => pins.drive(pin, Drives::High),
            Mode::Out(Out::Open, pull) if place.is_high => pins.listen(pin, pull),
            Mode::Out(..) => pins.drive(pin, Drives::Low),
            Mode::In(pull, _) => pins.listen(pin, pull),
            Mode::None => pins.listen(pin, Pull::None),
        }
    }
}

/// The pin that the script names, by its number on the case or by its letters.
fn asked(values: &dyn Values) -> Result<Pin, Fault> {
    const NAMES: [&str; Pin::ALL.len()] = ["pa7", "pa6", "pa4", "pb3", "pb2", "pc3", "pc1", "pc0"];
    let given: Value = values.argument(0)?;
    let is_it = |(pin, name): &(Pin, &str)| match values.read_as::<Text>(given) {
        Some(text) => values.text(text).eq_ignore_ascii_case(name.as_bytes()),
        None => values.number(given) == Some(pin.number().into()),
    };
    Pin::ALL.into_iter().zip(NAMES).find(is_it).map(|(pin, _)| pin).ok_or(Fault::BadArgument(0))
}

/// How the script wants a pin.
fn mode(values: &mut dyn Values) -> Result<Mode, Fault> {
    let how: Object = values.argument(0)?;
    let direction: OneOf<Direction> = values.field(how, "direction")?;
    let pull: Option<OneOf<Pulled>> = values.field(how, "pull")?;
    let pull = pull.map_or(Pull::None, |pull| pull.0.0);
    if direction.0 == Direction::Out {
        let out: Option<OneOf<Out>> = values.field(how, "outMode")?;
        return Ok(Mode::Out(out.map_or(Out::Open, |out| out.0), pull));
    }
    let way: Option<OneOf<In>> = values.field(how, "inMode")?;
    Ok(match way.map_or(In::Digital, |way| way.0) {
        In::Analog => Mode::In(Pull::None, None),
        In::Digital => Mode::In(pull, None),
        In::Interrupt => {
            let edge: Option<OneOf<Edge>> = values.field(how, "edge")?;
            Mode::In(pull, Some(edge.map_or(Edge::Rising, |edge| edge.0)))
        }
    })
}
