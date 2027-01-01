// SPDX-License-Identifier: GPL-3.0-only

//! Signals below 1 GHz: the module `subghz`.
//!
//! To listen, a script needs nobody. It sends a file only with the yes of the person to its page, only where the region
//! allows it or the person turned more on, and what Back stopped is never sent again by itself.

use core::cell::Cell;

use oxiflipper_files::Fault as Wrong;
use oxiflipper_ports::codes::{BinRaw, Key, Preset, Protocol, Refused, Signal, Step, is_frequency, real_frequency};
use oxiflipper_ports::{Antenna, Barred, Copies, Permit, Stop, Stopped, Tuning, Untuned, Used};
use oxiflipper_script::{Choice, Fault, Object, OneOf, Text, Value, Values};
use oxiflipper_storage::Error;
use oxiflipper_transmit::{How, Sending, Tools, Trouble, What, Which as Button, place, read, send};

use super::Ports;
use super::devices::{Called, Device, Drivers, Halt, Job, Needs, Which};
use super::life::{Reply, refuse};
use super::paths::{On, Where};
use super::things::things;
use crate::work::{Refusal, Use};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    SetUp,
    End,
    Listen,
    Idle,
    State,
    Strength,
    Frequency,
    SetFrequency,
    IsOutside,
    Send,
}

things! {
    Does, Which::SubGhz.first();
    SubGhz {
        "setup": Does::SetUp,
        "end": Does::End,
        "setRx": Does::Listen,
        "setIdle": Does::Idle,
        "getState": Does::State,
        "getRssi": Does::Strength,
        "getFrequency": Does::Frequency,
        "setFrequency": Does::SetFrequency,
        "isExternal": Does::IsOutside,
        "transmitFile": Does::Send,
    }
}

/// Where the radio is until the script says something else, in hertz.
const FIRST: u32 = 433_920_000;
/// Between two times of the same recording, in milliseconds. Both numbers are Momentum's (Read, `js_subghz.c`).
const BETWEEN: u64 = 200;

#[derive(Clone, Copy)]
struct Side(Antenna);

impl Choice for Side {
    const CHOICES: &'static [(&'static str, Self)] =
        &[("internal", Self(Antenna::Inside)), ("external", Self(Antenna::Outside))];
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modulation {
    Am650,
    Am270,
    Fm238,
    Fm476,
}

impl Choice for Modulation {
    const CHOICES: &'static [(&'static str, Self)] =
        &[("AM650", Self::Am650), ("AM270", Self::Am270), ("FM238", Self::Fm238), ("FM476", Self::Fm476)];
}

impl Modulation {
    const fn preset(self) -> Preset {
        match self {
            Self::Am650 => Preset::Am650,
            Self::Am270 => Preset::Am270,
            Self::Fm238 => Preset::Fm238,
            Self::Fm476 => Preset::Fm476,
        }
    }
}

/// The yes of the person, for a sender that wants to know what it is.
struct Yes<'p>(#[expect(dead_code, reason = "that it is there is all that it says")] &'p dyn Permit);

impl Permit for Yes<'_> {}

/// How the script set the radio up.
struct Station {
    /// The one that answered. It is no other one until the script sets it up again.
    from: Antenna,
    hertz: u32,
    modulation: Modulation,
    /// The script wants it to, and this job does.
    is_listening: bool,
    hears: bool,
}

impl Station {
    /// Goes there, and is silent.
    fn tunes(&mut self, ports: &mut Ports<'_>) -> Result<Used, Refusal> {
        self.hears = false;
        let preset = self.modulation.preset();
        let registers = preset.registers().bytes();
        let copies = Copies::default();
        let tuning = Tuning { hertz: self.hertz, registers, from: self.from, is_isolated: false, copies };
        ports.drivers.radio.as_deref_mut().ok_or(Refusal::Later)?.tune(&tuning).map_err(untuned)
    }

    fn strength(&mut self, ports: &mut Ports<'_>) -> Result<f64, Refusal> {
        if !self.hears {
            self.tunes(ports)?;
        }
        let radio = ports.drivers.radio.as_deref_mut().ok_or(Refusal::Later)?;
        let tenths = radio.listen().1.strength().ok_or(Refusal::NoRadio)?;
        self.hears = true;
        Ok(f64::from(tenths) / 10.0)
    }
}

pub struct Errand {
    place: Where,
    /// What the script asked for, if it did.
    times: Option<u32>,
    /// Something of it may be on the air. One that was stopped after that is over.
    has_begun: Cell<bool>,
}

pub struct SubGhz {
    station: Option<Station>,
}

impl SubGhz {
    pub const fn new() -> Self {
        Self { station: None }
    }
}

impl Device for SubGhz {
    fn module(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        Ok(values.new_handle(Thing::SubGhz.id(), 0)?.into())
    }

    fn wants(&self, class: u8, item: u8) -> Option<Use> {
        match find(class, item)? {
            Does::Send => Some(Use::Radio),
            // It gives a module on the pins its power.
            Does::SetUp => Some(Use::Power),
            _ => None,
        }
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: Called,
        job: &mut Option<Job>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let does = find(called.class, called.item).ok_or(Refusal::Later.fault())?;
        let station = match (does, &mut self.station) {
            (Does::SetUp, Some(_)) => return Err(Refusal::SetUp.fault()),
            (Does::SetUp, none) => {
                let settings = values.argument::<Option<Object>>(0)?;
                let radio = settings.map(|settings| values.field::<Option<OneOf<Side>>>(settings, "radio"));
                let from = radio.transpose()?.flatten().map_or(Antenna::Automatic, |OneOf(Side(antenna))| antenna);
                let (hertz, modulation) = (real_frequency(FIRST), Modulation::Am650);
                let mut station = Station { from, hertz, modulation, is_listening: false, hears: false };
                station.from = match station.tunes(ports).map_err(Refusal::fault)? {
                    Used::Inside => Antenna::Inside,
                    Used::Outside => Antenna::Outside,
                };
                *none = Some(station);
                return Ok(Value::UNDEFINED.into());
            }
            (_, None) => return Err(Refusal::NotSetUp.fault()),
            (_, Some(station)) => station,
        };
        let answer = match does {
            Does::SetUp | Does::End => {
                let silent = station.tunes(ports);
                self.station = None;
                // Whoever is done with it does not mind that a module is gone.
                _ = silent;
                Value::UNDEFINED
            }
            Does::Listen => {
                let modulation = values.argument::<Option<OneOf<Modulation>>>(0)?;
                let modulation = modulation.map_or(Modulation::Am650, |OneOf(modulation)| modulation);
                if !station.is_listening || station.modulation != modulation {
                    (station.modulation, station.hears) = (modulation, false);
                    station.strength(ports).map_err(Refusal::fault)?;
                    station.is_listening = true;
                }
                Value::UNDEFINED
            }
            Does::Idle => {
                if core::mem::take(&mut station.is_listening) {
                    station.tunes(ports).map_err(Refusal::fault)?;
                }
                Value::UNDEFINED
            }
            // While it sends, the script waits.
            Does::State => values.new_text(if station.is_listening { b"RX" } else { b"IDLE" })?,
            Does::Strength if station.is_listening => {
                values.new_number(station.strength(ports).map_err(Refusal::fault)?)?
            }
            Does::Strength => Value::UNDEFINED,
            Does::Frequency => values.new_number(station.hertz.into())?,
            Does::SetFrequency => {
                if station.is_listening {
                    return Err(Refusal::NotIdle.fault());
                }
                let hertz = values.argument::<f64>(0)? as u32;
                if !is_frequency(hertz) {
                    return Err(Refusal::OutOfReach.fault());
                }
                station.hertz = real_frequency(hertz);
                values.new_number(station.hertz.into())?
            }
            Does::IsOutside => Value::bool(station.from == Antenna::Outside),
            Does::Send => {
                let given: Text = values.argument(0)?;
                let place = Where::new(values.text(given)).ok().filter(|place| place.on == On::Card);
                let place = place.filter(|place| !place.is_secret() && !place.is_root());
                let place = place.ok_or(Fault::BadArgument(0))?;
                // As in Momentum, none and less than none are what is usual.
                let times = values.argument::<Option<f64>>(1)?.map(|times| times as u32).filter(|times| *times > 0);
                *job = Some(Job::SubGhz(Errand { place, times, has_begun: Cell::new(false) }));
                return Ok(Reply::Later);
            }
        };
        Ok(answer.into())
    }

    fn needs(&self, _: &Job, _: Option<&dyn Values>) -> Option<Needs> {
        Some(Needs { room: (64, 1), is_long: true })
    }

    fn does(&mut self, values: &mut dyn Values, job: &mut Job, ports: &mut Ports<'_>) -> Result<Option<Value>, Halt> {
        let (Job::SubGhz(errand), Some(station)) = (job, &mut self.station) else { return Err(Refusal::Later.into()) };
        if errand.has_begun.get() {
            return Ok(Some(Value::FALSE));
        }
        match sends(errand, station, ports)? {
            Ok(()) => Ok(Some(Value::TRUE)),
            Err(trouble) => Err(wrong(values, &errand.place, &trouble).into()),
        }
    }

    fn rests(&mut self, _: &mut Ports<'_>) {
        // Whoever has the radio sees to it that it is silent.
        if let Some(station) = &mut self.station {
            station.hears = false;
        }
    }
}

/// Sends the file as often as it has to go. When this is stopped, the radio is silent at once.
fn sends(errand: &Errand, station: &mut Station, ports: &mut Ports<'_>) -> Result<Result<(), Trouble>, Stopped> {
    const GONE: Trouble = Trouble::Radio(Untuned::NoRadio);
    let (here, path) = (ports.here, errand.place.as_str());
    let (Some(codes), Ok(at)) = (ports.drivers.codes.as_deref(), place(path)) else { return Ok(Err(GONE)) };
    let mut bits = BinRaw::EMPTY;
    let file = here.wait(read(&mut ports.files, codes, at, &mut bits))?.map(|(saved, _)| {
        let is_recording = matches!(saved.signal, Signal::Raw(_));
        let is_whole = matches!(&saved.signal, Signal::Code(code) if goes_whole(code.protocol()));
        (saved.radio.frequency, is_recording, if is_recording || is_whole { 1 } else { 10 })
    });
    let (hertz, is_recording, usual) = match file {
        Ok(file) => file,
        Err(trouble) => return Ok(Err(trouble)),
    };
    if core::mem::take(&mut station.is_listening) {
        _ = station.tunes(ports);
    }
    station.hears = false;
    let times = errand.times.unwrap_or(usual);
    let (rounds, each) = if is_recording { (times, 1) } else { (1, times) };
    let permit = ports.drivers.permit.map(Yes);
    for round in 0..rounds {
        if round > 0 {
            here.wait(ports.clock.sleep(BETWEEN))?;
        }
        let Drivers { radio: Some(radio), cipher: Some(cipher), codes: Some(codes), limits, .. } = &mut ports.drivers
        else {
            return Ok(Err(GONE));
        };
        let how = Sending {
            which: Button::Key(Key::Ok),
            how: How::Times(each),
            seed: None,
            moves: Step::By(1),
            limits: *limits,
            antenna: station.from,
            copies: Copies::default(),
        };
        let begins = |_, _| errand.has_begun.set(true);
        let tools = Tools { files: &mut ports.files, radio: &mut **radio, cipher: &mut **cipher, codes: &mut **codes };
        // It is dropped when the job has to stop, so it hears of nothing by itself.
        let stop = Stop::new();
        let sent = here.wait(send(&What::File(path), &how, &|| None, tools, permit.as_ref(), &stop, &begins))?;
        station.hertz = real_frequency(hertz);
        if let Err(trouble) = sent.and_then(|sent| sent.map_or(Ok(()), |sent| sent.end)) {
            return Ok(Err(trouble));
        }
    }
    Ok(Ok(()))
}

/// Whether one time of it is all that a receiver wants. Momentum sends every other kind ten times, as if somebody held the
/// key (Read, `js_subghz.c`).
const fn goes_whole(protocol: Protocol) -> bool {
    use Protocol::{CameAtomo, CameTwee, HormannHsm, NiceFlorS, PowerSmart};
    matches!(protocol, CameAtomo | CameTwee | HormannHsm | NiceFlorS | PowerSmart)
}

const fn untuned(why: Untuned) -> Refusal {
    match why {
        Untuned::NoModule => Refusal::NoOutsideRadio,
        Untuned::NoRadio => Refusal::NoRadio,
        Untuned::OutOfReach => Refusal::OutOfReach,
        // Those of the file: ours are good.
        Untuned::BadRegisters => Refusal::BadSignal,
    }
}

fn wrong(values: &mut dyn Values, place: &Where, trouble: &Trouble) -> Fault {
    let why = match trouble {
        Trouble::Card(Error::Full) => Refusal::CardFull,
        Trouble::Card(Error::InUse) => Refusal::InUse,
        Trouble::Card(_) => Refusal::Unopened,
        Trouble::File { error, .. } => match error.fault {
            Wrong::Missing(field) => return refuse(values, Refusal::LacksField, field),
            Wrong::OtherKind | Wrong::OtherVersion(_) => Refusal::NotASignal,
            Wrong::Unknown => Refusal::UnknownSignal,
            _ => Refusal::BadSignal,
        },
        Trouble::Invalid => Refusal::BadSignal,
        Trouble::Radio(why) => untuned(*why),
        Trouble::Barred(Barred::Region | Barred::Usual) => Refusal::NotInRegion,
        Trouble::Barred(Barred::NoRegion) => Refusal::NoRegion,
        Trouble::Barred(Barred::OutOfReach) => Refusal::OutOfReach,
        Trouble::Barred(Barred::TimeUp { minutes }) => Refusal::RegionLimit(*minutes),
        Trouble::Refused(Refused::CannotBeSent | Refused::NoSuchButton) => Refusal::CannotBeSent,
        // Which one that is, no script hears.
        Trouble::Refused(Refused::NoMaker | Refused::NoSeed | Refused::NoTable) => Refusal::NoMakerKey,
        Trouble::Unasked => Refusal::Unsaid,
        Trouble::Late => Refusal::SlowCard,
    };
    refuse(values, why, place.shown().as_str())
}
