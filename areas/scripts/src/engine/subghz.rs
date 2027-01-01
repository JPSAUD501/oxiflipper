// SPDX-License-Identifier: GPL-3.0-only

//! Signals below 1 GHz: the module `subghz`.
//!
//! To listen, a script needs nobody. It sends a file only with the yes of the person to its page, only where the region
//! allows it or the person turned more on, and what Back stopped is never sent again by itself.

use core::cell::Cell;
use core::future::poll_fn;

use oxiflipper_files::Fault as Wrong;
use oxiflipper_ports::codes::{
    BinRaw, Cipher, Codes, Key, Preset, Protocol, Refused, Signal, Step, is_frequency, real_frequency,
};
use oxiflipper_ports::{Antenna, Barred, Copies, Limits, Permit, Radio, Stop, Tuning, Untuned, Used};
use oxiflipper_script::{CallId, Choice, Class, Fault, Object, OneOf, ScriptDoor, Text, Value, Values};
use oxiflipper_storage::Error;
use oxiflipper_transmit::{How, Sending, Tools, Trouble, What, Which as Button, place, read, send};

use super::Ports;
use super::devices::{Called, Device, Needs, Which};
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

/// What a script has of the radio for one job. The radio rests when that is over.
pub struct Air<'p> {
    radio: Option<&'p mut dyn Radio>,
    cipher: Option<&'p mut dyn Cipher>,
    codes: Option<&'p mut dyn Codes>,
    permit: Option<&'p dyn Permit>,
    limits: Limits,
    /// In this job, and not in one before a pause.
    is_listening: bool,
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
    is_listening: bool,
}

impl Station {
    /// Goes there, and is silent.
    fn tunes(&self, air: &mut Air<'_>) -> Result<Used, Refusal> {
        air.is_listening = false;
        let preset = self.modulation.preset();
        let registers = preset.registers().bytes();
        let copies = Copies::default();
        let tuning = Tuning { hertz: self.hertz, registers, from: self.from, is_isolated: false, copies };
        air.radio.as_deref_mut().ok_or(Refusal::Later)?.tune(&tuning).map_err(untuned)
    }

    fn strength(&self, air: &mut Air<'_>) -> Result<f64, Refusal> {
        if !air.is_listening {
            self.tunes(air)?;
        }
        let radio = air.radio.as_deref_mut().ok_or(Refusal::Later)?;
        let tenths = radio.listen().1.strength().ok_or(Refusal::NoRadio)?;
        air.is_listening = true;
        Ok(f64::from(tenths) / 10.0)
    }
}

struct Errand {
    call: CallId,
    place: Where,
    /// What the script asked for, if it did.
    times: Option<u32>,
    /// Something of it may be on the air. One that was stopped after that is over.
    has_begun: Cell<bool>,
}

#[derive(Default)]
pub struct SubGhz {
    station: Option<Station>,
    errand: Option<Errand>,
}

impl Device for SubGhz {
    const CLASSES: &'static [Class] = CLASSES;
    type Held<'p> = Air<'p>;

    fn holds<'p>(ports: &mut Ports<'p>) -> Air<'p> {
        let drivers = &mut ports.drivers;
        Air {
            radio: drivers.radio.take(),
            cipher: drivers.cipher.take(),
            codes: drivers.codes.take(),
            permit: drivers.permit,
            limits: drivers.limits,
            is_listening: false,
        }
    }

    fn new(_: &str) -> Self {
        Self::default()
    }

    fn module(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        Ok(values.new_handle(Thing::SubGhz.id(), 0)?.into())
    }

    fn wants(class: u8, item: u8) -> Option<Use> {
        match find(class, item)? {
            Does::Send => Some(Use::Radio),
            // It gives a module on the pins its power.
            Does::SetUp => Some(Use::Power),
            _ => None,
        }
    }

    fn call(&mut self, values: &mut dyn Values, called: Called, air: &mut Air<'_>) -> Result<Reply, Fault> {
        let does = find(called.class, called.item).ok_or(Refusal::Later.fault())?;
        let station = match (does, &mut self.station) {
            (Does::SetUp, Some(_)) => return Err(Refusal::SetUp.fault()),
            (Does::SetUp, none) => {
                let settings = values.argument::<Option<Object>>(0)?;
                let radio = settings.map(|settings| values.field::<Option<OneOf<Side>>>(settings, "radio"));
                let from = radio.transpose()?.flatten().map_or(Antenna::Automatic, |OneOf(Side(antenna))| antenna);
                let mut station =
                    Station { from, hertz: real_frequency(FIRST), modulation: Modulation::Am650, is_listening: false };
                station.from = match station.tunes(air).map_err(Refusal::fault)? {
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
                let silent = station.tunes(air);
                self.station = None;
                // Whoever is done with it does not mind that a module is gone.
                _ = silent;
                Value::UNDEFINED
            }
            Does::Listen => {
                let modulation = values.argument::<Option<OneOf<Modulation>>>(0)?;
                let modulation = modulation.map_or(Modulation::Am650, |OneOf(modulation)| modulation);
                if !station.is_listening || station.modulation != modulation {
                    (station.modulation, air.is_listening) = (modulation, false);
                    station.strength(air).map_err(Refusal::fault)?;
                    station.is_listening = true;
                }
                Value::UNDEFINED
            }
            Does::Idle => {
                if core::mem::take(&mut station.is_listening) {
                    station.tunes(air).map_err(Refusal::fault)?;
                }
                Value::UNDEFINED
            }
            // While it sends, the script waits.
            Does::State => values.new_text(if station.is_listening { b"RX" } else { b"IDLE" })?,
            Does::Strength if station.is_listening => {
                values.new_number(station.strength(air).map_err(Refusal::fault)?)?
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
                self.errand = Some(Errand { call: called.id, place, times, has_begun: Cell::new(false) });
                return Ok(Reply::Later);
            }
        };
        Ok(answer.into())
    }

    fn left(&mut self, call: CallId) {
        self.errand.take_if(|errand| errand.call == call);
    }

    fn needs(&self, _: Option<&dyn Values>) -> Option<Needs> {
        self.errand.as_ref().map(|_| Needs { room: Some((64, 1)), is_long: true })
    }

    async fn does(&mut self, script: &mut dyn ScriptDoor, air: &mut Self::Held<'_>, ports: &mut Ports<'_>) {
        let (Some(errand), Some(station)) = (&self.errand, &mut self.station) else { return };
        let Some(values) = script.values() else { return };
        let sent = if errand.has_begun.get() { Ok(false) } else { sends(errand, station, air, ports).await };
        let Some(Errand { call, place, .. }) = self.errand.take() else { return };
        match sent {
            Ok(is_sent) => script.answer(call, Value::bool(is_sent)),
            Err(trouble) => {
                let fault = wrong(values, &place, &trouble);
                script.fail(call, fault)
            }
        };
    }

    fn gives_up(&mut self) -> Option<CallId> {
        self.errand.take().map(|errand| errand.call)
    }
}

/// Sends the file as often as it has to go. When this is dropped, the radio is silent at once.
async fn sends(
    errand: &Errand,
    station: &mut Station,
    air: &mut Air<'_>,
    ports: &mut Ports<'_>,
) -> Result<bool, Trouble> {
    let path = errand.place.as_str();
    let file = {
        let mut bits = BinRaw::EMPTY;
        let codes = air.codes.as_deref().ok_or(Trouble::Radio(Untuned::NoRadio))?;
        let (saved, _) = read(&mut ports.files, codes, place(path)?, &mut bits).await?;
        let is_recording = matches!(saved.signal, Signal::Raw(_));
        let is_whole = matches!(&saved.signal, Signal::Code(code) if goes_whole(code.protocol()));
        (saved.radio.frequency, is_recording, if is_recording || is_whole { 1 } else { 10 })
    };
    let (hertz, is_recording, usual) = file;
    if core::mem::take(&mut station.is_listening) {
        _ = station.tunes(air);
    }
    air.is_listening = false;
    let times = errand.times.unwrap_or(usual);
    let (rounds, each) = if is_recording { (times, 1) } else { (1, times) };
    let permit = air.permit.map(Yes);
    // The job drops all of this when it has to stop.
    let stop = Stop::new();
    for round in 0..rounds {
        if round > 0 {
            let next = ports.clock.now() + BETWEEN;
            poll_fn(|cx| ports.clock.poll_until(cx, next)).await;
        }
        let (Some(radio), Some(cipher), Some(codes)) =
            (air.radio.as_deref_mut(), air.cipher.as_deref_mut(), air.codes.as_deref_mut())
        else {
            return Err(Trouble::Radio(Untuned::NoRadio));
        };
        let how = Sending {
            which: Button::Key(Key::Ok),
            how: How::Times(each),
            seed: None,
            moves: Step::By(1),
            limits: air.limits,
            antenna: station.from,
            copies: Copies::default(),
        };
        let begins = |_, _| errand.has_begun.set(true);
        let tools = Tools { files: &mut ports.files, radio, cipher, codes };
        let sent = send(&What::File(path), &how, &|| None, tools, permit.as_ref(), &stop, &begins).await?;
        station.hertz = real_frequency(hertz);
        if let Some(sent) = sent {
            sent.end?;
        }
    }
    Ok(true)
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
