// SPDX-License-Identifier: GPL-3.0-only

//! Another device on the pins of a serial port: the module `serial`.
//!
//! What comes in waits in a buffer until the script reads it. When that is full, the rest is lost, as in Momentum.

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_ports::{ByteFormat, HeardByte, Parity, SerialEar, SerialLine, StopBits, Taken, Uart};
use oxiflipper_script::{Bytes, CallId, Choice, Class, Fault, List, Object, OneOf, ScriptDoor, Text, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Given, Needs, Which, taken};
use super::life::{Reply, Source, What};
use super::things::things;
use crate::work::Refusal;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    SetUp,
    End,
    Write,
    Read,
    ReadBytes,
    ReadLine,
    ReadAny,
    Expect,
}

things! {
    Does, Which::Serial.first();
    Serial {
        "setup": Does::SetUp,
        "end": Does::End,
        "write": Does::Write,
        "read": Does::Read,
        "readBytes": Does::ReadBytes,
        "readln": Does::ReadLine,
        "readAny": Does::ReadAny,
        "expect": Does::Expect,
    }
}

/// What a word of the script stands for.
#[derive(Clone, Copy)]
struct Means<T>(T);

impl Choice for Means<Uart> {
    const CHOICES: &'static [(&'static str, Self)] = &[("usart", Self(Uart::First)), ("lpuart", Self(Uart::Second))];
}

/// How many bits.
impl Choice for Means<u8> {
    const CHOICES: &'static [(&'static str, Self)] = &[("6", Self(6)), ("7", Self(7)), ("8", Self(8)), ("9", Self(9))];
}

impl Choice for Means<Parity> {
    const CHOICES: &'static [(&'static str, Self)] =
        &[("none", Self(Parity::None)), ("even", Self(Parity::Even)), ("odd", Self(Parity::Odd))];
}

impl Choice for Means<StopBits> {
    const CHOICES: &'static [(&'static str, Self)] = &[
        ("0.5", Self(StopBits::Half)),
        ("1", Self(StopBits::One)),
        ("1.5", Self(StopBits::OneAndHalf)),
        ("2", Self(StopBits::Two)),
    ];
}

/// How many bytes wait for the script, and so also the most that it can ask for at once.
const ROOM: usize = 512;
/// How many go out in one part.
const PIECE: usize = 64;
const SPEEDS: core::ops::RangeInclusive<u32> = 100..=4_000_000;

/// What came and nobody read, the oldest first.
struct Ring {
    bytes: [u8; ROOM],
    first: usize,
    count: usize,
}

impl Ring {
    fn push(&mut self, bytes: &[u8]) {
        for byte in bytes.iter().take(ROOM - self.count) {
            self.bytes[(self.first + self.count) % ROOM] = *byte;
            self.count += 1;
        }
    }

    fn at(&self, place: usize) -> Option<u8> {
        (place < self.count).then(|| self.bytes[(self.first + place) % ROOM])
    }

    fn drop_first(&mut self, count: usize) {
        let count = count.min(self.count);
        (self.first, self.count) = ((self.first + count) % ROOM, self.count - count);
    }

    /// Takes the first ones out.
    fn take<'b>(&mut self, count: usize, into: &'b mut [u8; ROOM]) -> &'b [u8] {
        let count = count.min(self.count);
        for (at, place) in into[..count].iter_mut().enumerate() {
            *place = self.at(at).unwrap_or(0);
        }
        self.drop_first(count);
        &into[..count]
    }

    /// Whether the bytes before this place are those of the pattern.
    fn ends_with(&self, end: usize, pattern: Pattern, values: &dyn Values) -> bool {
        let length = pattern.length(values);
        length <= end && (0..length).all(|at| self.at(end - length + at) == pattern.byte(values, at))
    }
}

/// The port, once the script set it up.
pub struct Port<'p> {
    ear: Given<'p, dyn SerialEar + 'p>,
    is_open: bool,
}

impl Port<'_> {
    fn open(&mut self, line: &SerialLine) -> Result<Result<(), Taken>, Refusal> {
        let begun = self.ear.get()?.begin(line, false);
        self.is_open = begun.is_ok();
        Ok(begun)
    }

    fn rest(&mut self) {
        if core::mem::take(&mut self.is_open)
            && let Ok(ear) = self.ear.get()
        {
            ear.rest();
        }
    }
}

impl Drop for Port<'_> {
    fn drop(&mut self) {
        self.rest();
    }
}

#[derive(Clone, Copy)]
struct Errand {
    call: CallId,
    does: Does,
    /// How many bytes it wants.
    count: usize,
    /// How far it is with what it sends: which argument, and which of its bytes.
    sent: (usize, usize),
    until: Option<u64>,
    is_late: bool,
}

pub struct Serial {
    /// How it was set up.
    line: Option<SerialLine>,
    ring: Ring,
    errand: Option<Errand>,
    /// Something came that the errand did not look at, and that who listens did not hear of.
    is_new: bool,
    is_news: bool,
    /// Something else took the port, and the script does not know it yet.
    lost: Option<Taken>,
}

impl Device for Serial {
    const CLASSES: &'static [Class] = CLASSES;
    type Held<'p> = Port<'p>;

    fn holds<'p>(ports: &mut Ports<'p>) -> Port<'p> {
        let drivers = &mut ports.drivers;
        Port { ear: Given::new(drivers.serial.take(), drivers.permit), is_open: false }
    }

    fn new(_: &str) -> Self {
        let ring = Ring { bytes: [0; ROOM], first: 0, count: 0 };
        Self { line: None, ring, errand: None, is_new: false, is_news: false, lost: None }
    }

    fn module(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let module = values.new_handle(Thing::Serial.id(), 0)?;
        let data = Source::Device(Which::Serial, 0).give(values)?;
        values.set(module, "data", data)?;
        Ok(module.into())
    }

    fn call(&mut self, values: &mut dyn Values, called: Called, port: &mut Port<'_>) -> Result<Reply, Fault> {
        let does = find(called.class, called.item).ok_or(Refusal::Later.fault())?;
        match does {
            Does::SetUp => {
                if self.line.is_some() {
                    return Err(Refusal::SetUp.fault());
                }
                let line = line(values)?;
                port.open(&line).map_err(Refusal::fault)?.map_err(|by| taken(values, &by))?;
                self.line = Some(line);
                self.ring.drop_first(ROOM);
                return Ok(Value::UNDEFINED.into());
            }
            Does::End => {
                port.rest();
                (self.line, self.lost) = (None, None);
                self.ring.drop_first(ROOM);
                return Ok(Value::UNDEFINED.into());
            }
            _ if self.line.is_none() => return Err(Refusal::NotSetUp.fault()),
            _ => {}
        }
        let (mut count, mut patience) = (0, None);
        match does {
            Does::Read | Does::ReadBytes => {
                count = values.argument::<u32>(0)? as usize;
                if !(1..=ROOM).contains(&count) {
                    return Err(Fault::BadArgument(0));
                }
                patience = values.argument::<Option<u32>>(1)?;
            }
            Does::ReadLine | Does::ReadAny => patience = values.argument::<Option<u32>>(0)?,
            Does::Expect => {
                let is_wrong = |pattern: Pattern| !(1..=ROOM).contains(&pattern.length(values));
                if patterns(values)?.count() == 0 || patterns(values)?.any(is_wrong) {
                    return Err(Fault::BadArgument(0));
                }
                patience = values.argument::<Option<u32>>(1)?;
            }
            _ => {
                for (at, value) in (0..).map_while(|at| Some((at, values.given(usize::from(at))?))) {
                    let is_there = Pattern::of(values, value).is_some() || byte(values, value).is_some();
                    if !is_there {
                        return Err(Fault::BadArgument(at));
                    }
                }
            }
        }
        let until = patience.map(|patience| called.now + u64::from(patience));
        self.errand = Some(Errand { call: called.id, does, count, sent: (0, 0), until, is_late: false });
        self.is_new = true;
        Ok(Reply::Later)
    }

    fn left(&mut self, call: CallId) {
        self.errand.take_if(|errand| errand.call == call);
    }

    fn hears(&mut self, cx: &mut Context<'_>, port: &mut Port<'_>) -> bool {
        let Some(line) = &self.line else { return false };
        if !port.is_open && self.lost.is_none() {
            // It was paused, and somebody else may have the port by now.
            self.lost = port.open(line).ok().and_then(Result::err);
        }
        let Some(ear) = port.ear.get().ok().filter(|_| port.is_open) else { return self.lost.is_some() };
        let mut has_come = false;
        let mut bytes = [0; PIECE];
        // Whoever sends without an end cannot keep the script from its turn.
        for _ in 0..ROOM / PIECE {
            match ear.poll_hear(cx, &mut bytes) {
                Poll::Ready(HeardByte::Bytes(count)) => {
                    self.ring.push(bytes.get(..count).unwrap_or_default());
                    (self.is_new, self.is_news, has_come) = (true, true, true);
                }
                Poll::Ready(HeardByte::Broken(_)) => {}
                Poll::Ready(HeardByte::Taken(by)) => {
                    self.lost = Some(by);
                    return true;
                }
                Poll::Pending => return has_come,
            }
        }
        true
    }

    fn happened(&mut self) -> Option<(u8, What)> {
        core::mem::take(&mut self.is_news).then_some((0, What::Nothing))
    }

    fn passes(&mut self, now: u64, _: &mut Port<'_>) -> Option<u64> {
        let errand = self.errand.as_mut()?;
        errand.is_late = errand.until.is_some_and(|until| until <= now);
        errand.until.filter(|_| !errand.is_late)
    }

    fn needs(&self, _: Option<&dyn Values>) -> Option<Needs> {
        let errand = self.errand.as_ref()?;
        let is_due = match errand.does {
            Does::Write => true,
            _ => self.is_new || errand.is_late || self.lost.is_some(),
        };
        is_due.then_some(Needs { room: Some((64 + self.ring.count, 4)), is_long: false })
    }

    async fn does(&mut self, script: &mut dyn ScriptDoor, port: &mut Self::Held<'_>, _: &mut Ports<'_>) {
        let Some(errand) = self.errand else { return };
        let Some(values) = script.values() else { return };
        let answer = if let Some(by) = self.lost.take() {
            // The next function finds out whether it is free again.
            port.rest();
            Err(taken(values, &by))
        } else if errand.does == Does::Write {
            self.sends(values, port).await
        } else {
            self.is_new = false;
            self.reads(values, errand)
        };
        match answer {
            Ok(None) => return,
            Ok(Some(value)) => script.answer(errand.call, value),
            Err(fault) => script.fail(errand.call, fault),
        };
        self.errand = None;
    }

    fn gives_up(&mut self) -> Option<CallId> {
        self.errand.take().map(|errand| errand.call)
    }
}

impl Serial {
    /// What the script waits for, or nothing while it is not there.
    fn reads(&mut self, values: &mut dyn Values, errand: Errand) -> Result<Option<Value>, Fault> {
        let mut into = [0; ROOM];
        let ring = &mut self.ring;
        let is_full = ring.count == ROOM;
        let count = match errand.does {
            Does::ReadAny if ring.count > 0 => ring.count,
            Does::ReadLine => {
                let end = (0..ring.count).find(|at| matches!(ring.at(*at), Some(b'\r' | b'\n')));
                if let Some(end) = end {
                    let line = values.new_text(ring.take(end, &mut into))?;
                    // Some end a line with both, and the other one may still be on its way.
                    let is_both = ring.at(0) == Some(b'\r') && ring.at(1) == Some(b'\n');
                    ring.drop_first(1 + usize::from(is_both));
                    // As in Momentum, an empty one is nothing.
                    return Ok(Some(if end == 0 { Value::UNDEFINED } else { line }));
                }
                if is_full { ring.count } else { 0 }
            }
            Does::Expect => {
                for end in 1..=ring.count {
                    let found = patterns(values)?.position(|pattern| ring.ends_with(end, pattern, values));
                    if let Some(number) = found {
                        ring.drop_first(end);
                        return values.new_number(number as f64).map(Some);
                    }
                }
                let longest = patterns(values)?.map(|pattern| pattern.length(values)).max().unwrap_or(1);
                // What is left can only be the start of one.
                ring.drop_first((ring.count + 1).saturating_sub(longest));
                return Ok(errand.is_late.then_some(Value::UNDEFINED));
            }
            _ if ring.count >= errand.count => errand.count,
            _ => 0,
        };
        let count = if count == 0 && errand.is_late { ring.count } else { count };
        if count == 0 {
            return Ok(errand.is_late.then_some(Value::UNDEFINED));
        }
        let bytes = ring.take(count, &mut into);
        if errand.does == Does::ReadBytes { values.new_buffer(bytes) } else { values.new_text(bytes) }.map(Some)
    }

    /// Sends a piece of what the script gave.
    async fn sends(&mut self, values: &mut dyn Values, port: &mut Port<'_>) -> Result<Option<Value>, Fault> {
        let Some(Errand { sent: (argument, at), .. }) = &mut self.errand else { return Ok(None) };
        let Some(given) = values.given(*argument) else { return Ok(Some(Value::UNDEFINED)) };
        let mut piece = [0; PIECE];
        let mut count = 0;
        match Pattern::of(values, given) {
            Some(all) => {
                let bytes = (*at..all.length(values)).map(|at| all.byte(values, at).unwrap_or(0));
                piece.iter_mut().zip(bytes).for_each(|(place, byte)| (*place, count) = (byte, count + 1));
            }
            None if *at == 0 => (piece[0], count) = (byte(values, given).unwrap_or(0), 1),
            None => {}
        }
        if count == 0 {
            (*argument, *at) = (*argument + 1, 0);
            return Ok(None);
        }
        let ear = port.ear.get().map_err(Refusal::fault)?;
        match poll_fn(|cx| ear.poll_send(cx, &piece[..count])).await {
            Ok(count) => *at += count,
            Err(by) => {
                port.rest();
                return Err(taken(values, &by));
            }
        }
        Ok(None)
    }
}

/// Some bytes that a script gives, in one of the ways that it can.
#[derive(Clone, Copy)]
enum Pattern {
    Text(Text),
    Bytes(Bytes),
    Numbers(List),
}

impl Pattern {
    fn of(values: &dyn Values, value: Value) -> Option<Self> {
        if let Some(list) = values.read_as::<List>(value) {
            let is_whole = (0..values.length(list)).all(|at| byte(values, values.element(list, at)).is_some());
            return is_whole.then_some(Self::Numbers(list));
        }
        let bytes = || values.read_as::<Bytes>(value).map(Self::Bytes);
        values.read_as::<Text>(value).map(Self::Text).or_else(bytes)
    }

    fn length(self, values: &dyn Values) -> usize {
        match self {
            Self::Text(text) => values.text(text).len(),
            Self::Bytes(bytes) => values.bytes(bytes).len(),
            Self::Numbers(list) => values.length(list),
        }
    }

    fn byte(self, values: &dyn Values, at: usize) -> Option<u8> {
        match self {
            Self::Text(text) => values.text(text).get(at).copied(),
            Self::Bytes(bytes) => values.bytes(bytes).get(at).copied(),
            Self::Numbers(list) => byte(values, values.element(list, at)),
        }
    }
}

fn byte(values: &dyn Values, value: Value) -> Option<u8> {
    u8::try_from(values.read_as::<u32>(value)?).ok()
}

/// What `expect` waits for: one, or a list of them.
fn patterns(values: &dyn Values) -> Result<impl Iterator<Item = Pattern>, Fault> {
    let given: Value = values.argument(0)?;
    let one = Pattern::of(values, given);
    let list = values.read_as::<List>(given).filter(|_| one.is_none());
    let count = list.map_or(0, |list| values.length(list));
    let is_whole = one.is_some()
        || list.is_some_and(|list| (0..count).all(|at| Pattern::of(values, values.element(list, at)).is_some()));
    if !is_whole {
        return Err(Fault::BadArgument(0));
    }
    let many = (0..count).filter_map(move |at| Pattern::of(values, values.element(list?, at)));
    Ok(one.into_iter().chain(many))
}

fn line(values: &mut dyn Values) -> Result<SerialLine, Fault> {
    let (OneOf(Means(uart)), speed): (OneOf<Means<Uart>>, u32) = (values.argument(0)?, values.argument(1)?);
    if !SPEEDS.contains(&speed) {
        return Err(Fault::BadArgument(1));
    }
    let mut format = ByteFormat { bits: 8, parity: Parity::None, stop: StopBits::One };
    if let Some(framing) = values.argument::<Option<Object>>(2)? {
        if let Some(OneOf(Means(bits))) = values.field(framing, "dataBits")? {
            format.bits = bits;
        }
        if let Some(OneOf(Means(parity))) = values.field(framing, "parity")? {
            format.parity = parity;
        }
        if let Some(OneOf(Means(stop))) = values.field(framing, "stopBits")? {
            format.stop = stop;
        }
    }
    let has_parity = format.parity != Parity::None;
    let is_whole = matches!(format.stop, StopBits::One | StopBits::Two);
    // The parity is one of the bits that the port counts, and it counts from 7 to 9. The second port has no half ones.
    if (format.bits == 6 && !has_parity) || (format.bits == 9 && has_parity) || (uart == Uart::Second && !is_whole) {
        return Err(Fault::BadArgument(2));
    }
    Ok(SerialLine { uart, speed, format, sends_high: None, lines: None, inverts: false })
}
