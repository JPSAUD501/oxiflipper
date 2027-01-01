// SPDX-License-Identifier: GPL-3.0-only

//! Chips on two wires of the header: the module `i2c`.

use core::future::poll_fn;

use oxiflipper_ports::NoAnswer;
use oxiflipper_script::{Bytes, Fault, List, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Halt, Job, Needs, Which, given, taken};
use super::life::Reply;
use super::things::things;
use crate::work::Refusal;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    IsReady,
    Write,
    Read,
    WriteRead,
}

things! {
    Does, Which::I2c.first();
    I2c {
        "isDeviceReady": Does::IsReady,
        "write": Does::Write,
        "read": Does::Read,
        "writeRead": Does::WriteRead,
    }
}

/// The most that goes out in one talk: a page of the largest memories, with its address of two bytes.
const GIVES: usize = 258;
/// The most that comes back.
const READS: usize = 256;

#[derive(Clone, Copy)]
pub struct Errand {
    does: Does,
    /// As the script writes it, which is twice the one that the chip has.
    address: u8,
    reads: usize,
    /// In milliseconds, besides what the bytes take.
    patience: u32,
}

/// The wires, once the script used them.
pub struct I2c {
    is_taken: bool,
}

impl I2c {
    pub const fn new() -> Self {
        Self { is_taken: false }
    }
}

impl Device for I2c {
    fn module(&mut self, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::I2c.id().into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: Called,
        job: &mut Option<Job>,
        _: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let does = find(called.class, called.item).ok_or(Refusal::Later.fault())?;
        let address = u8::try_from(values.argument::<u32>(0)?).map_err(|_| Fault::BadArgument(0))?;
        let mut reads = 0;
        let mut at = 1;
        if matches!(does, Does::Write | Does::WriteRead) {
            gives(values, &mut [0; GIVES])?;
            at += 1;
        }
        if matches!(does, Does::Read | Does::WriteRead) {
            reads = values.argument::<u32>(at)? as usize;
            if !(1..=READS).contains(&reads) {
                return Err(Fault::BadArgument(at));
            }
            at += 1;
        }
        let patience: Option<u32> = values.argument(at)?;
        *job = Some(Job::I2c(Errand { does, address, reads, patience: patience.unwrap_or(1) }));
        Ok(Reply::Later)
    }

    fn needs(&self, job: &Job, _: Option<&dyn Values>) -> Option<Needs> {
        let Job::I2c(errand) = job else { return None };
        Some(Needs { room: (64 + errand.reads, 4), is_long: false })
    }

    fn does(&mut self, values: &mut dyn Values, job: &mut Job, ports: &mut Ports<'_>) -> Result<Option<Value>, Halt> {
        let Job::I2c(errand) = *job else { return Err(Refusal::Later.into()) };
        let (mut given, mut read) = ([0; GIVES], [0; READS]);
        let count = if matches!(errand.does, Does::Write | Does::WriteRead) { gives(values, &mut given)? } else { 0 };
        let (given, read) = (&given[..count], &mut read[..errand.reads]);
        let wires = given!(ports.drivers, wires)?;
        if !self.is_taken {
            wires.take(false).map_err(|by| taken(values, &by))?;
            self.is_taken = true;
        }
        // The last bit says whether it reads, so no chip has an odd one.
        let mut is_there = errand.address.is_multiple_of(2);
        if is_there {
            // At 100 kHz ten bytes take 0.9 ms.
            let time = u64::from(errand.patience) + 1 + (given.len() + read.len()) as u64 / 10;
            let into = &mut *read;
            let talk = move || poll_fn(move |cx| wires.poll_talk(cx, errand.address >> 1, given, into));
            let answer: Option<Result<(), NoAnswer>> = ports.here.wait(ports.clock.within(time, talk))?;
            if answer.is_none() {
                // It ends where it is, and the wires are free for the next one.
                self.rests(ports);
            }
            is_there = answer == Some(Ok(()));
        }
        Ok(Some(match errand.does {
            Does::IsReady | Does::Write => Value::bool(is_there),
            Does::Read | Does::WriteRead if is_there => values.new_buffer(read)?,
            Does::Read | Does::WriteRead => Value::UNDEFINED,
        }))
    }

    fn rests(&mut self, ports: &mut Ports<'_>) {
        if core::mem::take(&mut self.is_taken)
            && let Ok(wires) = given!(ports.drivers, wires)
        {
            wires.rest();
        }
    }
}

/// Writes what the script gives to the chip there, and says how many bytes that is.
fn gives(values: &dyn Values, into: &mut [u8; GIVES]) -> Result<usize, Fault> {
    let wrong = Fault::BadArgument(1);
    let given: Value = values.argument(1)?;
    if let Some(list) = values.read_as::<List>(given) {
        let count = values.length(list);
        if count == 0 {
            return Err(wrong);
        }
        for (at, place) in into.get_mut(..count).ok_or(wrong)?.iter_mut().enumerate() {
            let byte = values.read_as::<u32>(values.element(list, at)).and_then(|byte| u8::try_from(byte).ok());
            *place = byte.ok_or(wrong)?;
        }
        return Ok(count);
    }
    let bytes = values.argument::<Bytes>(1).map(|bytes| values.bytes(bytes))?;
    into.get_mut(..bytes.len()).ok_or(wrong)?.copy_from_slice(bytes);
    Ok(bytes.len())
}
