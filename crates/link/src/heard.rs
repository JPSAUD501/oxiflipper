// SPDX-License-Identifier: GPL-3.0-only

//! What a program said, read once into numbers that stay beside its message.
//!
//! No message has a type here. A row of a table says what each field has to be, so one more message costs its row.

use oxiflipper_protocol::{
    Broken, Shape, Value, key,
    oxi::{Effect, Operation, Request},
    pb::{HeardMain, OXI},
    value,
};

use crate::catalog::{Area, KINDS, KINDS_OF_OURS, OLD, Row, area_of};

/// The fields of a message that are kept: by their numbers up to 15.
const PLACES: usize = 16;
/// The fields of a message inside of the one that is asked for come from here on.
pub const INSIDE: u32 = 4;

/// What a field has to be, in four bits. The limits are those that the definitions have.
#[derive(Clone, Copy)]
enum Kind {
    /// It is left out.
    Skip,
    /// A message, which has the kinds of the next row in the table.
    Inside,
    Text,
    Text32,
    Text255,
    Bytes,
    Bytes16,
    Number,
    Signed,
    Bool,
    UpTo1,
    UpTo2,
    UpTo3,
    UpTo4,
    UpTo5,
    UpTo7,
}

impl Kind {
    const fn of(field: Shape) -> Self {
        match field {
            Shape::Unknown => Self::Skip,
            Shape::Message(_) => Self::Inside,
            Shape::Text(usize::MAX) => Self::Text,
            Shape::Text(32) => Self::Text32,
            Shape::Text(255) => Self::Text255,
            Shape::Bytes(usize::MAX) => Self::Bytes,
            Shape::Bytes(16) => Self::Bytes16,
            Shape::Uint32 => Self::Number,
            Shape::Int32 => Self::Signed,
            Shape::Bool => Self::Bool,
            Shape::Choice(1) => Self::UpTo1,
            Shape::Choice(2) => Self::UpTo2,
            Shape::Choice(3) => Self::UpTo3,
            Shape::Choice(4) => Self::UpTo4,
            Shape::Choice(5) => Self::UpTo5,
            Shape::Choice(7) => Self::UpTo7,
            Shape::Text(_) | Shape::Bytes(_) | Shape::Choice(_) => panic!("no kind has this limit"),
        }
    }
}

/// The largest number of each kind, or the most bytes.
const MOST: [u32; 16] = {
    let any = u32::MAX;
    [any, any, any, 32, 255, any, 16, any, any, any, 1, 2, 3, 4, 5, 7]
};

/// The kinds of up to sixteen fields, four bits for each.
#[derive(Clone, Copy)]
pub(crate) struct Kinds(pub u64);

impl Kinds {
    /// The first is field 1.
    pub const fn of(fields: &[Shape]) -> Self {
        let (mut all, mut at) = (0, 0);
        while at < fields.len() {
            all |= (Kind::of(fields[at]) as u64) << (4 * (at + 1));
            at += 1;
        }
        Self(all)
    }

    const fn only(field: u32, kind: Kind) -> Self {
        Self((kind as u64) << (4 * field))
    }

    const fn at(self, field: u32) -> u8 {
        if field < PLACES as u32 { (self.0 >> (4 * field)) as u8 & 15 } else { 0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    None,
    /// What it asks for is known, and its fields are not as they have to be. Whoever may not do it hears that first.
    Fields,
    /// It is a message, and a value in it makes no sense.
    Value,
    Wire,
}

/// Everything that is known of a message. Its texts are places in the message.
pub(crate) struct Values {
    pub command: u32,
    pub has_next: bool,
    /// The number of the last content that it has, or 0.
    pub content: u32,
    pub fault: Fault,
    /// The one of the old messages that it is.
    pub old: Option<&'static Row>,
    /// What it asks for in our words, if the number is not 0.
    ours: Operation,
    /// The number of that in `oxi.proto`, which its answer has too.
    pub number: u32,
    /// Where the message of `ours` is.
    payload: u32,
    has: u16,
    at: [u32; PLACES],
}

impl Values {
    /// All of its bits are 0.
    pub const EMPTY: Self = Self {
        command: 0,
        has_next: false,
        content: 0,
        fault: Fault::None,
        old: None,
        ours: Operation::Hello,
        number: 0,
        payload: 0,
        has: 0,
        at: [0; PLACES],
    };

    /// Reads as much as there is. What a message carries comes last in every client that is known, so the rest is there also
    /// when that is broken or cut.
    pub fn read(&mut self, message: &[u8]) {
        *self = Self::EMPTY;
        if let Err(broken) = self.read_main(message) {
            self.went_wrong(broken);
        }
    }

    pub fn ours(&self) -> Option<Operation> {
        (self.number != 0).then_some(self.ours)
    }

    fn went_wrong(&mut self, broken: Broken) {
        if self.fault == Fault::None {
            self.fault = if broken == Broken::Wire { Fault::Wire } else { Fault::Value };
        }
    }

    fn read_main(&mut self, message: &[u8]) -> Result<(), Broken> {
        let mut rest = message;
        while !rest.is_empty() {
            let (number, kind) = key(&mut rest)?;
            if number > HeardMain::HAS_NEXT {
                self.content = number;
            }
            let value = value(&mut rest, kind)?;
            let read = match number {
                HeardMain::COMMAND_ID => value.uint32().map(|number| self.command = number),
                HeardMain::COMMAND_STATUS => value.number().map(|_| ()),
                HeardMain::HAS_NEXT => value.number().map(|number| self.has_next = number != 0),
                _ => self.read_content(message, number, value),
            };
            if let Err(broken) = read {
                self.went_wrong(broken);
            }
        }
        Ok(())
    }

    fn read_content(&mut self, message: &[u8], number: u32, value: Value<'_>) -> Result<(), Broken> {
        let old = OLD.iter().find(|row| u32::from(row.number) == number);
        if old.is_none() && number != OXI {
            return Ok(());
        }
        let part = value.bytes(usize::MAX)?;
        (self.old, self.number, self.has) = (old, 0, 0);
        self.at = [0; PLACES];
        if let Some(row) = old {
            return if row.kinds == 0 { Ok(()) } else { self.read_fields(message, part, row.kinds, 0) };
        }
        // The request is in a message of its own, and what it asks for in one more.
        let Some((_, request)) = last(part, |number| number == 1)? else { return Ok(()) };
        let Some((number, payload)) = last(request, |number| Operation::of(number).is_some())? else { return Ok(()) };
        let Some(operation) = Operation::of(number) else { return Ok(()) };
        (self.ours, self.number, self.payload) = (operation, number, place(message, payload));
        let own = KINDS_OF_OURS.iter().find(|(one, _)| *one == operation);
        match own {
            Some((_, kinds)) => {
                let read = self.read_fields(message, payload, *kinds, 0);
                if read.is_err() && area_of(operation) != Area::Link {
                    self.fault = Fault::Fields;
                    return Ok(());
                }
                read
            }
            // Whoever does it reads the rest. What it acts on is for the record, and all of it has to be sound.
            None => self.read_kinds(message, payload, Kinds::only(operation.target(), Kind::Text), 0, 0),
        }
    }

    fn read_fields(&mut self, message: &[u8], part: &[u8], kinds: u8, base: u32) -> Result<(), Broken> {
        self.read_kinds(message, part, KINDS[usize::from(kinds)], kinds, base)
    }

    fn read_kinds(&mut self, message: &[u8], mut rest: &[u8], kinds: Kinds, row: u8, base: u32) -> Result<(), Broken> {
        while !rest.is_empty() {
            let (number, wire) = key(&mut rest)?;
            let value = value(&mut rest, wire)?;
            let kind = kinds.at(number);
            if kind == Kind::Skip as u8 {
                continue;
            }
            let at = (base + number) as usize % PLACES;
            self.has |= 1 << at;
            let most = MOST[usize::from(kind)];
            self.at[at] = if kind == Kind::Inside as u8 {
                self.read_fields(message, value.bytes(usize::MAX)?, row + 1, INSIDE)?;
                continue;
            } else if kind <= Kind::Bytes16 as u8 {
                let bytes = value.bytes(most as usize)?;
                if kind < Kind::Bytes as u8 && core::str::from_utf8(bytes).is_err() {
                    return Err(Broken::Value);
                }
                place(message, bytes)
            } else if kind == Kind::Signed as u8 {
                value.int32()?.cast_unsigned()
            } else if kind == Kind::Bool as u8 {
                u32::from(value.number()? != 0)
            } else {
                let number = value.uint32()?;
                if number > most {
                    return Err(Broken::Value);
                }
                number
            };
        }
        Ok(())
    }
}

/// The last field with such a number, which has to be a message.
fn last(mut bytes: &[u8], is_it: fn(u32) -> bool) -> Result<Option<(u32, &[u8])>, Broken> {
    let mut found = None;
    while !bytes.is_empty() {
        let (number, kind) = key(&mut bytes)?;
        let value = value(&mut bytes, kind)?;
        if is_it(number) {
            found = Some((number, value.bytes(usize::MAX)?));
        }
    }
    Ok(found)
}

/// Where a part of a message is, and how long. No message has more than 64 KB.
fn place(message: &[u8], part: &[u8]) -> u32 {
    ((part.as_ptr().addr() - message.as_ptr().addr()) << 16 | part.len()) as u32
}

/// A message that a program sent, as long as it is here.
#[derive(Clone, Copy)]
pub struct Heard<'a> {
    pub(crate) values: &'a Values,
    pub(crate) message: &'a [u8],
}

impl<'a> Heard<'a> {
    /// The number of its content in `flipper.proto`. Ours is not one of those.
    #[expect(clippy::misnamed_getters, reason = "`number` of the values is that of ours")]
    pub fn number(&self) -> u32 {
        self.values.content
    }

    /// What it asks for, in our words.
    pub fn operation(&self) -> Option<Operation> {
        self.values.ours()
    }

    /// The same with its fields, for whoever [knows it](Request::read_for) to read.
    pub fn request(&self) -> Request<'a> {
        self.values
            .ours()
            .map_or(Request::Unknown, |operation| Request::unread(operation, self.part(self.values.payload)))
    }

    /// Whether a field is there, also with the value of an empty one.
    pub fn has(&self, field: u32) -> bool {
        self.values.has & 1 << (field as usize % PLACES) != 0
    }

    pub fn value(&self, field: u32) -> u32 {
        self.values.at[field as usize % PLACES]
    }

    pub fn bytes(&self, field: u32) -> &'a [u8] {
        self.part(self.value(field))
    }

    pub fn text(&self, field: u32) -> &'a str {
        core::str::from_utf8(self.bytes(field)).unwrap_or_default()
    }

    fn part(&self, place: u32) -> &'a [u8] {
        let (start, length) = (place as usize >> 16, place as usize & 0xFFFF);
        self.message.get(start..start + length).unwrap_or_default()
    }

    /// What it acts on, for the record of what was done.
    pub(crate) fn target(&self) -> &'a str {
        let field = match self.values.old {
            Some(row) => row.target.into(),
            None => self.values.ours().map_or(0, Operation::target),
        };
        if field == 0 { "" } else { self.text(field) }
    }

    pub(crate) fn meaning(&self) -> (Area, Effect, &'static str) {
        if let Some(operation) = self.values.ours() {
            return (area_of(operation), operation.effect(), operation.name());
        }
        self.values.old.map_or((Area::Link, Effect::Open, ""), |row| (row.area, row.effect, row.name))
    }
}
