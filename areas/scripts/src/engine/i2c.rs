// SPDX-License-Identifier: GPL-3.0-only

//! Chips on two wires of the header: the module `i2c`.

use core::future::poll_fn;

use oxiflipper_ports::{Clock, NoAnswer, Wires};
use oxiflipper_script::{Bytes, CallId, Class, Fault, List, ScriptDoor, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Given, Needs, Which, taken};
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

/// The wires, once the script used them.
pub struct Bus<'p> {
    wires: Given<'p, dyn Wires + 'p>,
    is_taken: bool,
}

impl Bus<'_> {
    fn rest(&mut self) {
        if core::mem::take(&mut self.is_taken)
            && let Ok(wires) = self.wires.get()
        {
            wires.rest();
        }
    }
}

impl Drop for Bus<'_> {
    fn drop(&mut self) {
        self.rest();
    }
}

/// The most that goes out in one talk: a page of the largest memories, with its address of two bytes.
const GIVES: usize = 258;
/// The most that comes back.
const READS: usize = 256;

#[derive(Clone, Copy)]
struct Errand {
    call: CallId,
    does: Does,
    /// As the script writes it, which is twice the one that the chip has.
    address: u8,
    reads: usize,
    /// In milliseconds, besides what the bytes take.
    patience: u32,
}

pub struct I2c {
    errand: Option<Errand>,
}

impl Device for I2c {
    const CLASSES: &'static [Class] = CLASSES;
    type Held<'p> = Bus<'p>;

    fn holds<'p>(ports: &mut Ports<'p>) -> Bus<'p> {
        let drivers = &mut ports.drivers;
        Bus { wires: Given::new(drivers.wires.take(), drivers.permit), is_taken: false }
    }

    fn new(_: &str) -> Self {
        Self { errand: None }
    }

    fn module(&mut self, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::I2c.id().into())
    }

    fn call(&mut self, values: &mut dyn Values, called: Called, _: &mut Bus<'_>) -> Result<Reply, Fault> {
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
        self.errand = Some(Errand { call: called.id, does, address, reads, patience: patience.unwrap_or(1) });
        Ok(Reply::Later)
    }

    fn left(&mut self, call: CallId) {
        self.errand.take_if(|errand| errand.call == call);
    }

    fn needs(&self, _: Option<&dyn Values>) -> Option<Needs> {
        let errand = self.errand.as_ref()?;
        Some(Needs { room: Some((64 + errand.reads, 4)), is_long: false })
    }

    async fn does(&mut self, script: &mut dyn ScriptDoor, bus: &mut Self::Held<'_>, ports: &mut Ports<'_>) {
        let Some(errand) = self.errand else { return };
        let Some(values) = script.values() else { return };
        let answer = errand.talk(values, bus, ports.clock).await;
        self.errand = None;
        match answer {
            Ok(value) => script.answer(errand.call, value),
            Err(fault) => script.fail(errand.call, fault),
        };
    }

    fn gives_up(&mut self) -> Option<CallId> {
        self.errand.take().map(|errand| errand.call)
    }
}

impl Errand {
    async fn talk(self, values: &mut dyn Values, bus: &mut Bus<'_>, clock: &dyn Clock) -> Result<Value, Fault> {
        let (mut given, mut read) = ([0; GIVES], [0; READS]);
        let count = if matches!(self.does, Does::Write | Does::WriteRead) { gives(values, &mut given)? } else { 0 };
        let (given, read) = (&given[..count], &mut read[..self.reads]);
        let wires = bus.wires.get().map_err(Refusal::fault)?;
        if !bus.is_taken {
            wires.take(false).map_err(|by| taken(values, &by))?;
            bus.is_taken = true;
        }
        // The last bit says whether it reads, so no chip has an odd one.
        let mut is_there = self.address.is_multiple_of(2);
        if is_there {
            // At 100 kHz ten bytes take 0.9 ms.
            let time = u64::from(self.patience) + 1 + (given.len() + read.len()) as u64 / 10;
            let into = &mut *read;
            let talk = move || poll_fn(move |cx| wires.poll_talk(cx, self.address >> 1, given, into));
            let answer: Option<Result<(), NoAnswer>> = clock.within(time, talk).await;
            if answer.is_none() {
                // It ends where it is, and the wires are free for the next one.
                bus.rest();
            }
            is_there = answer == Some(Ok(()));
        }
        match self.does {
            Does::IsReady | Does::Write => Ok(Value::bool(is_there)),
            Does::Read | Does::WriteRead if is_there => values.new_buffer(read),
            Does::Read | Does::WriteRead => Ok(Value::UNDEFINED),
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
