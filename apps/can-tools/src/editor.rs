// SPDX-License-Identifier: GPL-3.0-only

//! A signal that is described or changed, as a list of its fields.

use core::fmt;

use oxiflipper_can::{Bits, Dbc, Id, Message, Number, Order, Signal, Word};
use oxiflipper_design::{Action, Content, Detail, Key, Line, List, Name, Row, Text, Touch, View};
use oxiflipper_kit::{Answer, Ask};

use crate::kept::FileName;
use crate::words::Words;

/// Room for the two lines of a `.dbc` file.
pub type DbcText = Text<512>;

pub struct Draft {
    /// None is one that is not on the card yet.
    pub file: Option<FileName>,
    before: Form,
    now: Form,
}

/// A [`Signal`] that may still have no name and no ID.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Form {
    name: Word,
    id: Option<Id>,
    start: u8,
    length: u8,
    order: Order,
    is_signed: bool,
    factor: Number,
    offset: Number,
    unit: Word,
    least: Number,
    most: Number,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Id,
    DecimalId,
    Start,
    Length,
    Order,
    Signed,
    Factor,
    Offset,
    Unit,
    Least,
    Most,
    Dbc,
    Undo,
    Delete,
    Save,
}

/// What keeps a draft from being saved.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lack {
    /// It is asked for.
    Field(Field),
    /// The bits go past the end of a message.
    Room,
}

impl Form {
    /// A number of one byte, as it is in the message.
    fn new() -> Self {
        Self {
            name: Word::default(),
            id: None,
            start: 0,
            length: 8,
            order: Order::Little,
            is_signed: false,
            factor: Number::ONE,
            offset: Number::ZERO,
            unit: Word::default(),
            least: Number::ZERO,
            most: Number::ZERO,
        }
    }

    fn of(signal: &Signal) -> Self {
        let Signal { name, id, bits, is_signed, factor, offset, unit, least, most } = *signal;
        let (start, length, order) = (bits.start(), bits.length(), bits.order());
        Self { name, id: Some(id), start, length, order, is_signed, factor, offset, unit, least, most }
    }

    fn signal(&self) -> Result<Signal, Lack> {
        let Self { name, id, start, length, order, is_signed, factor, offset, unit, least, most } = *self;
        if name.is_empty() {
            return Err(Lack::Field(Field::Name));
        }
        let id = id.ok_or(Lack::Field(Field::Id))?;
        let bits = Bits::new(start, length, order).filter(|bits| bits.fits(Message::LONGEST)).ok_or(Lack::Room)?;
        Ok(Signal { name, id, bits, is_signed, factor, offset, unit, least, most })
    }
}

impl Draft {
    pub fn new() -> Self {
        Self { file: None, before: Form::new(), now: Form::new() }
    }

    /// Without a file it is one from elsewhere, which is not saved here yet.
    pub fn of(file: Option<FileName>, signal: &Signal) -> Self {
        let now = Form::of(signal);
        Self { before: if file.is_some() { now } else { Form::new() }, now, file }
    }

    pub fn has_changed(&self) -> bool {
        self.now != self.before
    }

    pub fn has_new_name(&self) -> bool {
        self.now.name != self.before.name
    }

    pub fn undo(&mut self) {
        self.now = self.before;
    }

    pub fn signal(&self) -> Result<Signal, Lack> {
        self.now.signal()
    }

    pub fn name(&self) -> &str {
        self.now.name.as_str()
    }

    /// As it is in a `.dbc` file. None is that something is missing.
    pub fn as_dbc(&self) -> Option<DbcText> {
        self.signal().ok().map(|signal| DbcText::from_format(format_args!("{}", Dbc(&signal))))
    }

    fn fields(&self) -> impl Iterator<Item = Field> {
        let (is_whole, has_changed, is_saved) = (self.signal().is_ok(), self.has_changed(), self.file.is_some());
        let all = [
            (Field::Name, true),
            (Field::Id, true),
            (Field::DecimalId, true),
            (Field::Start, true),
            (Field::Length, true),
            (Field::Order, true),
            (Field::Signed, true),
            (Field::Factor, true),
            (Field::Offset, true),
            (Field::Unit, true),
            (Field::Least, true),
            (Field::Most, true),
            (Field::Dbc, is_whole),
            (Field::Undo, has_changed),
            (Field::Delete, is_saved),
            // One Up from the first row.
            (Field::Save, true),
        ];
        all.into_iter().filter_map(|(field, is_there)| is_there.then_some(field))
    }

    pub fn count(&self) -> usize {
        self.fields().count()
    }

    pub fn field(&self, at: usize) -> Option<Field> {
        self.fields().nth(at)
    }

    pub fn place_of(&self, field: Field) -> usize {
        self.fields().position(|other| other == field).unwrap_or(0)
    }

    /// Whether the touch changed the value of this row.
    pub fn change(&mut self, field: Field, touch: Touch, is_ok: bool) -> bool {
        let turns = is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right));
        match field {
            Field::Order if turns => {
                self.now.order = if self.now.order == Order::Little { Order::Big } else { Order::Little };
            }
            Field::Signed if turns => self.now.is_signed = !self.now.is_signed,
            _ => return false,
        }
        true
    }

    /// What OK asks for on this row.
    pub fn question(&self, field: Field, words: &'static Words) -> Option<Ask> {
        let now = &self.now;
        let text = |title, longest, text: &dyn fmt::Display| Ask::Text {
            title,
            longest,
            text: Line::from_format(format_args!("{text}")),
        };
        let number = |number: Number| words.language.number(number);
        // A new ID begins with nothing, so that nobody has to take a 0 away.
        let id = now.id.map_or(Line::default(), |id| Line::from_format(format_args!("{id}")));
        let decimal_id = now.id.map_or(Line::default(), |id| Line::from_format(format_args!("{}", id.dbc())));
        Some(match field {
            Field::Name => text(words.name, Word::LONGEST, &now.name.as_str()),
            Field::Id => text(words.id, 10, &id.as_str()),
            Field::DecimalId => text(words.decimal_id, 10, &decimal_id.as_str()),
            Field::Start => {
                let most = i32::from(Bits::MOST) - 1;
                Ask::Number { title: words.start, least: 0, most, number: now.start.into(), unit: "" }
            }
            Field::Length => {
                let most = Bits::MOST.into();
                Ask::Number { title: words.length, least: 1, most, number: now.length.into(), unit: "" }
            }
            Field::Factor => text(words.factor, Word::LONGEST, &number(now.factor).as_str()),
            Field::Offset => text(words.offset, Word::LONGEST, &number(now.offset).as_str()),
            Field::Unit => {
                Ask::Optional { title: words.unit, longest: Word::LONGEST, text: Line::of(now.unit.as_str()) }
            }
            Field::Least => text(words.least, Word::LONGEST, &number(now.least).as_str()),
            Field::Most => text(words.most, Word::LONGEST, &number(now.most).as_str()),
            Field::Order | Field::Signed | Field::Dbc | Field::Undo | Field::Delete | Field::Save => return None,
        })
    }

    /// Err says why the answer will not do.
    pub fn take(&mut self, field: Field, answer: Answer<'_>, words: &Words) -> Result<(), &'static str> {
        let now = &mut self.now;
        let number = |text: &str| {
            let mut plain = Line::default();
            text.chars().for_each(|letter| {
                plain.push(if letter == ',' { '.' } else { letter });
            });
            plain.as_str().parse::<Number>().map_err(|_| words.which_number)
        };
        let word = |text| Word::new(text).ok_or(words.too_long);
        match (field, answer) {
            (Field::Name, Answer::Text(text)) => now.name = word(text)?,
            (Field::Id, Answer::Text(text)) => now.id = Some(Id::from_hex(text).map_err(|_| words.which_id)?),
            (Field::DecimalId, Answer::Text(text)) => {
                now.id = Some(Id::from_dbc(text).map_err(|_| words.which_decimal_id)?);
            }
            (Field::Start, Answer::Number(number)) => now.start = number as u8,
            (Field::Length, Answer::Number(number)) => now.length = number as u8,
            (Field::Factor, Answer::Text(text)) => now.factor = number(text)?,
            (Field::Offset, Answer::Text(text)) => now.offset = number(text)?,
            (Field::Unit, Answer::Text(text)) => now.unit = word(text)?,
            (Field::Least, Answer::Text(text)) => now.least = number(text)?,
            (Field::Most, Answer::Text(text)) => now.most = number(text)?,
            _ => {}
        }
        Ok(())
    }

    pub fn show(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(field) = self.field(at) {
                self.show_field(field, words, show);
            }
        };
        let title = if self.file.is_some() { words.edit } else { words.new };
        let list = List { count: self.count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_field(&self, field: Field, words: &Words, show: &mut dyn FnMut(Row<'_>)) {
        let now = &self.now;
        let change = Action::press(words.change);
        let has_no_range = now.least == Number::ZERO && now.most == Number::ZERO;
        let mut value = |name, value: &dyn fmt::Display| {
            let value = Line::from_format(format_args!("{value}"));
            show(Row::new(name, change).detail(Detail::Text(Name(value.as_str()).into())));
        };
        let number = |number: Number| words.language.number(number);
        match field {
            Field::Name => value(words.name, &now.name.as_str()),
            Field::Id => match now.id {
                Some(id) => value(words.id, &id),
                None => value(words.id, &""),
            },
            Field::DecimalId => match now.id {
                Some(id) => value(words.decimal_id, &id.dbc()),
                None => value(words.decimal_id, &""),
            },
            Field::Start => value(words.start, &now.start),
            Field::Length => value(words.length, &now.length),
            Field::Order => {
                let order = if now.order == Order::Little { "little-endian" } else { "big-endian" };
                show(Row::new(words.byte_order, change).detail(Detail::Choice(order.into())));
            }
            Field::Signed => show(Row::new(words.signed, change).detail(Detail::Switch(now.is_signed))),
            Field::Factor => value(words.factor, &number(now.factor).as_str()),
            Field::Offset => value(words.offset, &number(now.offset).as_str()),
            Field::Unit if now.unit.is_empty() => value(words.unit, &words.none),
            Field::Unit => value(words.unit, &now.unit.as_str()),
            Field::Least if has_no_range => value(words.least, &words.none),
            Field::Least => value(words.least, &number(now.least).as_str()),
            Field::Most if has_no_range => value(words.most, &words.none),
            Field::Most => value(words.most, &number(now.most).as_str()),
            Field::Dbc => show(Row::new(words.as_dbc, Action::press(words.read)).detail(Detail::More)),
            Field::Undo => show(Row::of(Action::press(words.undo))),
            Field::Delete => show(Row::of(Action::press(words.delete))),
            Field::Save => show(Row::of(Action::press(words.save).commits())),
        }
    }
}
