// SPDX-License-Identifier: GPL-3.0-only

//! What the Bluetooth of the device says to everybody: the module `blebeacon`.

use oxiflipper_bluetooth::{Address, AddressKind, Beacon, LONGEST, Pace, Power};
use oxiflipper_ports::{LastingYes, Silent};
use oxiflipper_script::{Bytes, Fault, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Job, Which};
use super::life::Reply;
use super::things::things;
use crate::work::Refusal;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    IsOn,
    Configure,
    SetData,
    Start,
    Stop,
    KeepAlive,
}

things! {
    Does, Which::BleBeacon.first();
    BleBeacon {
        "isActive": Does::IsOn,
        "setConfig": Does::Configure,
        "setData": Does::SetData,
        "start": Does::Start,
        "stop": Does::Stop,
        "keepAlive": Does::KeepAlive,
    }
}

/// How a beacon is sent when the script does not say it: 0 dBm, and so many milliseconds from one to the next.
const POWER: i32 = 25;
const PACE: (u32, u32) = (50, 150);

/// How long a script that is over stays at a time, in milliseconds.
const STAY: u64 = 60 * 60 * 1000;

#[derive(Clone, Copy)]
struct Config {
    address: Address,
    pace: Pace,
    power: Power,
}

pub struct BleBeacon {
    config: Option<Config>,
    data: [u8; LONGEST],
    length: usize,
    is_on: bool,
    /// The script stays on the display after its last line, so that the person sees that it sends and can stop it.
    is_kept: bool,
    /// In this job, and not in one before a pause.
    is_sending: bool,
}

impl Device for BleBeacon {
    fn module(&mut self, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::BleBeacon.id().into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: Called,
        _: &mut Option<Job>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        match find(called.class, called.item).ok_or(Refusal::Later.fault())? {
            Does::IsOn => return Ok(Value::bool(self.is_on).into()),
            Does::Configure if self.is_on => return Err(Refusal::IsOn.fault()),
            Does::Configure => self.config = Some(config(values)?),
            Does::SetData => {
                let given = values.argument::<Bytes>(0).map(|bytes| values.bytes(bytes))?;
                self.data.get_mut(..given.len()).ok_or(Fault::BadArgument(0))?.copy_from_slice(given);
                self.length = given.len();
                if self.is_on {
                    self.send(ports)?;
                }
            }
            Does::Start if self.is_on => return Err(Refusal::IsOn.fault()),
            Does::Start => {
                self.send(ports)?;
                self.is_on = true;
            }
            Does::Stop if !self.is_on => return Err(Refusal::IsOff.fault()),
            Does::Stop => {
                self.rests(ports);
                self.is_on = false;
            }
            Does::KeepAlive => self.is_kept = values.argument(0)?,
        }
        Ok(Value::UNDEFINED.into())
    }

    fn passes(&mut self, _: u64, _: Option<&mut Job>, ports: &mut Ports<'_>) -> Option<u64> {
        // It was paused, and is on again with the script. Bluetooth answered before, and a script cannot do more about it.
        if self.is_on && !self.is_sending {
            _ = self.send(ports);
        }
        None
    }

    fn stays(&self, now: u64) -> Option<u64> {
        (self.is_on && self.is_kept).then_some(now + STAY)
    }

    fn rests(&mut self, ports: &mut Ports<'_>) {
        if core::mem::take(&mut self.is_sending)
            && let Some(beacons) = ports.drivers.beacons
        {
            beacons.rest();
        }
    }
}

impl BleBeacon {
    pub const fn new() -> Self {
        Self { config: None, data: [0; LONGEST], length: 0, is_on: false, is_kept: false, is_sending: false }
    }

    fn send(&mut self, ports: &mut Ports<'_>) -> Result<(), Fault> {
        let Some(Config { address, pace, power }) = self.config else { return Err(Refusal::NotSetUp.fault()) };
        let data = self.data.get(..self.length).unwrap_or_default();
        let beacon = Beacon::new(address, AddressKind::Public, pace, power, data).ok_or(Refusal::NotSetUp.fault())?;
        let permit = ports.drivers.permit.ok_or(Refusal::Unsaid.fault())?;
        let beacons = ports.drivers.beacons.ok_or(Refusal::Later.fault())?;
        if matches!(beacons.silent(), Some(Silent::NoStack | Silent::CannotDoIt)) {
            return Err(Refusal::NoBluetooth.fault());
        }
        beacons.send(&beacon, &LastingYes::from_permit(permit));
        self.is_sending = true;
        Ok(())
    }
}

fn config(values: &mut dyn Values) -> Result<Config, Fault> {
    let given = values.argument::<Bytes>(0).map(|bytes| values.bytes(bytes))?;
    let mut address: [u8; 6] = given.try_into().map_err(|_| Refusal::WrongLength(6).fault())?;
    // A script has it as the radio does, with the last byte first.
    address.reverse();
    let power = values.argument::<Option<i32>>(1)?.unwrap_or(POWER);
    let power = u8::try_from(power).ok().and_then(Power::of_step).ok_or(Fault::BadArgument(1))?;
    let least = values.argument::<Option<u32>>(2)?.unwrap_or(PACE.0);
    let most = values.argument::<Option<u32>>(3)?.unwrap_or(PACE.1);
    Ok(Config { address: Address(address), pace: Pace::between(least, most), power })
}
