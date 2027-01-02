// SPDX-License-Identifier: GPL-3.0-only

//! What a program said, read once into numbers that stay beside its message.
//!
//! No message has a type here. A row of a table says what each field has to be, so one more message costs its row.

use oxiflipper_protocol::{
    Broken, Places, Value, after, key,
    oxi::{Effect, Operation, Request},
    part,
    pb::{HeardMain, OXI},
    place, value,
};

use crate::catalog::{Area, FORMS, NO_FIELDS, OLD, Row, area_of, is_read_here};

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
    places: Places,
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
        places: Places::EMPTY,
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
        (self.old, self.number, self.places) = (old, 0, Places::EMPTY);
        if let Some(row) = old {
            // Nobody looks into one that has no fields.
            return match row.fields {
                NO_FIELDS => Ok(()),
                fields => self.places.read(message, part, after(FORMS, fields.into())),
            };
        }
        // The request is in a message of its own, and what it asks for in one more.
        let Some((_, request)) = last(part, |number| number == 1)? else { return Ok(()) };
        let Some((number, payload)) = last(request, |number| Operation::of(number).is_some())? else { return Ok(()) };
        let Some(operation) = Operation::of(number) else { return Ok(()) };
        (self.ours, self.number, self.payload) = (operation, number, place(message, payload));
        if !is_read_here(operation) {
            // Whoever does it reads the rest. What it acts on is for the record, and all of it has to be sound.
            return self.places.read_target(operation, message, payload);
        }
        let read = self.places.read_request(operation, message, payload);
        if read.is_err() && area_of(operation) != Area::Link {
            self.fault = Fault::Fields;
            return Ok(());
        }
        read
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
            .map_or(Request::Unknown, |operation| Request::unread(operation, part(self.message, self.values.payload)))
    }

    /// Whether a field is there, also with the value of an empty one.
    pub fn has(&self, field: u32) -> bool {
        self.values.places.has(field)
    }

    pub fn value(&self, field: u32) -> u32 {
        self.values.places.value(field)
    }

    pub fn bytes(&self, field: u32) -> &'a [u8] {
        part(self.message, self.value(field))
    }

    pub fn text(&self, field: u32) -> &'a str {
        core::str::from_utf8(self.bytes(field)).unwrap_or_default()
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
