// SPDX-License-Identifier: GPL-3.0-only

//! Reads any message by a row of a table, which says what each of its fields has to be. What it finds is numbers, each in
//! the place of its field, so one more message costs its row and no code.

use crate::{
    oxi::Operation,
    wire::{Broken, key, value},
};

/// What a field of a message has to be.
#[derive(Clone, Copy)]
pub enum Shape {
    /// No such number, or one that only the type of the message reads.
    Unknown,
    /// With the most bytes that it takes.
    Text(usize),
    Bytes(usize),
    Uint32,
    Int32,
    Bool,
    /// One of the numbers from 0 to this one.
    Choice(i32),
    Message(&'static [Shape]),
}

/// A [`Shape`] as it stays in the table: the kind in three bits, whether it is the last field of its message in one, and the
/// limit in the others.
#[derive(Clone, Copy)]
pub struct Form(u16);

const SKIP: u16 = 0;
const TEXT: u16 = 1;
const BYTES: u16 = 2;
const NUMBER: u16 = 3;
const SIGNED: u16 = 4;
const BOOL: u16 = 5;
const INSIDE_IT: u16 = 6;
const IS_LAST: u16 = 1 << 3;
const LIMIT: u32 = 4;
/// The limit of what has none.
const ANY: usize = 0xFFF;

impl Form {
    const fn of(shape: Shape, is_last: bool) -> Self {
        let (kind, most) = match shape {
            Shape::Unknown => (SKIP, 0),
            Shape::Text(most) => (TEXT, most),
            Shape::Bytes(most) => (BYTES, most),
            Shape::Uint32 => (NUMBER, usize::MAX),
            Shape::Choice(most) => (NUMBER, most.cast_unsigned() as usize),
            Shape::Int32 => (SIGNED, 0),
            Shape::Bool => (BOOL, 0),
            Shape::Message(_) => (INSIDE_IT, 0),
        };
        assert!(most < ANY || most == usize::MAX);
        let most = if most < ANY { most } else { ANY };
        Self(kind | if is_last { IS_LAST } else { 0 } | (most as u16) << LIMIT)
    }

    const fn is_last(self) -> bool {
        self.0 & IS_LAST != 0
    }

    const fn allows(self, number: usize) -> bool {
        let most = self.0 as usize >> LIMIT;
        number <= most || most == ANY
    }
}

/// How many [`forms`] these messages take.
pub const fn count(messages: &[&[Shape]]) -> usize {
    let (mut count, mut at) = (0, 0);
    while at < messages.len() {
        count += if messages[at].is_empty() { 1 } else { messages[at].len() };
        at += 1;
    }
    count
}

/// The fields of these messages, one after the other. A message that has another one in it comes right before that.
pub const fn forms<const COUNT: usize>(messages: &[&[Shape]]) -> [Form; COUNT] {
    let mut forms = [Form::of(Shape::Unknown, true); COUNT];
    let (mut next, mut at) = (0, 0);
    while at < messages.len() {
        let fields = messages[at];
        assert!(fields.len() < PLACES);
        let mut one = 0;
        while one < fields.len() {
            if let Shape::Message(inner) = fields[one] {
                assert!(is_same(inner, messages[at + 1]));
                assert!(fields.len() < INSIDE as usize && INSIDE as usize + inner.len() < PLACES);
            }
            forms[next + one] = Form::of(fields[one], one + 1 == fields.len());
            one += 1;
        }
        next += if fields.is_empty() { 1 } else { fields.len() };
        at += 1;
    }
    forms
}

/// Whether two messages have the same fields.
pub const fn is_same(one: &[Shape], other: &[Shape]) -> bool {
    if one.len() != other.len() {
        return false;
    }
    let mut at = 0;
    while at < one.len() {
        let is_same = match (one[at], other[at]) {
            (Shape::Message(one), Shape::Message(other)) => is_same(one, other),
            (one, other) => Form::of(one, false).0 == Form::of(other, false).0,
        };
        if !is_same {
            return false;
        }
        at += 1;
    }
    true
}

/// What comes after this many messages.
pub fn after(mut forms: &[Form], messages: usize) -> &[Form] {
    for _ in 0..messages {
        forms = own(forms).1;
    }
    forms
}

/// The fields of the first message, and the rest.
fn own(forms: &[Form]) -> (&[Form], &[Form]) {
    let end = forms.iter().position(|form| form.is_last()).map_or(forms.len(), |last| last + 1);
    forms.split_at_checked(end).unwrap_or_default()
}

/// The fields of a message that are kept: by their numbers up to 15.
const PLACES: usize = 16;
/// The fields of a message inside of the one that is read come from here on.
pub const INSIDE: u32 = 4;

/// What the fields of a message are. A text is where it is in the message, so this stays beside a message that comes and
/// goes.
#[derive(Clone, Copy)]
pub struct Places {
    has: u16,
    at: [u32; PLACES],
}

impl Places {
    /// All of its bits are 0.
    pub const EMPTY: Self = Self { has: 0, at: [0; PLACES] };

    /// Reads a part of a message whose fields are the first of `forms`. When a field comes twice the last one counts.
    pub fn read(&mut self, message: &[u8], part: &[u8], forms: &[Form]) -> Result<(), Broken> {
        *self = Self::EMPTY;
        self.read_from(message, part, forms, 0)
    }

    /// The same of what an operation is asked with.
    pub fn read_request(&mut self, operation: Operation, message: &[u8], part: &[u8]) -> Result<(), Broken> {
        self.read(message, part, after(Operation::FORMS, operation as usize))
    }

    /// Only the field that says what an operation acts on, for whoever leaves the rest to who does it. All of it has to be
    /// sound.
    pub fn read_target(&mut self, operation: Operation, message: &[u8], part: &[u8]) -> Result<(), Broken> {
        const MOST: usize = 7;
        static TARGET: [Form; MOST] = forms(&[&[
            Shape::Unknown,
            Shape::Unknown,
            Shape::Unknown,
            Shape::Unknown,
            Shape::Unknown,
            Shape::Unknown,
            Shape::Text(usize::MAX),
        ]]);
        self.read(message, part, TARGET.get(MOST - operation.target() as usize..).unwrap_or_default())
    }

    fn read_from(&mut self, message: &[u8], mut part: &[u8], forms: &[Form], base: usize) -> Result<(), Broken> {
        let (own, rest) = own(forms);
        while !part.is_empty() {
            let (number, kind) = key(&mut part)?;
            let value = value(&mut part, kind)?;
            let Some(form) = own.get(number as usize - 1) else { continue };
            let found = match form.0 & 7 {
                SKIP => continue,
                INSIDE_IT => {
                    self.read_from(message, value.bytes(usize::MAX)?, rest, INSIDE as usize)?;
                    0
                }
                kind @ (TEXT | BYTES) => {
                    let bytes = value.bytes(usize::MAX)?;
                    if !form.allows(bytes.len()) || kind == TEXT && core::str::from_utf8(bytes).is_err() {
                        return Err(Broken::Value);
                    }
                    place(message, bytes)
                }
                SIGNED => value.int32()?.cast_unsigned(),
                BOOL => u32::from(value.number()? != 0),
                _ => {
                    let number = value.uint32()?;
                    if !form.allows(number as usize) {
                        return Err(Broken::Value);
                    }
                    number
                }
            };
            let at = (base + number as usize) % PLACES;
            self.has |= 1 << at;
            self.at[at] = found;
        }
        Ok(())
    }

    /// Whether a field is there, also with the value of an empty one.
    pub const fn has(&self, field: u32) -> bool {
        self.has & 1 << (field as usize % PLACES) != 0
    }

    pub const fn value(&self, field: u32) -> u32 {
        self.at[field as usize % PLACES]
    }
}

/// Where a part of a message is, and how long. No message has more than 64 KB.
pub fn place(message: &[u8], part: &[u8]) -> u32 {
    ((part.as_ptr().addr() - message.as_ptr().addr()) << 16 | part.len()) as u32
}

/// The part that is at such a place.
pub fn part(message: &[u8], place: u32) -> &[u8] {
    let (start, length) = (place as usize >> 16, place as usize & 0xFFFF);
    message.get(start..start + length).unwrap_or_default()
}

/// The fields of a message beside the message, for the type that is made from them.
#[derive(Clone, Copy)]
pub struct Said<'a, 'p> {
    pub message: &'a [u8],
    pub places: &'p Places,
}

impl<'a> Said<'a, '_> {
    pub const fn has(self, field: u32) -> bool {
        self.places.has(field)
    }

    pub const fn number(self, field: u32) -> u32 {
        self.places.value(field)
    }

    pub const fn signed(self, field: u32) -> i32 {
        self.number(field).cast_signed()
    }

    pub const fn is(self, field: u32) -> bool {
        self.number(field) != 0
    }

    pub fn optional(self, field: u32) -> Option<u32> {
        self.has(field).then_some(self.number(field))
    }

    pub fn choice<C: Choice>(self, field: u32) -> C {
        C::of(self.number(field))
    }

    pub fn bytes(self, field: u32) -> &'a [u8] {
        part(self.message, self.number(field))
    }

    pub fn text(self, field: u32) -> &'a str {
        core::str::from_utf8(self.bytes(field)).unwrap_or_default()
    }

    /// The message that this one has in it.
    fn inside(self) -> Places {
        let mut inside = Places { has: self.places.has >> INSIDE, ..Places::EMPTY };
        inside.at[..PLACES - INSIDE as usize].copy_from_slice(&self.places.at[INSIDE as usize..]);
        inside
    }

    pub fn message<M: Flat<'a>>(self, field: u32) -> Option<M> {
        self.has(field).then(|| M::of(Said { message: self.message, places: &self.inside() }))
    }
}

/// A message whose fields are numbers and texts, which a row of a table describes.
pub trait Flat<'a>: Sized {
    /// What its fields have to be, from number 1 on.
    const FIELDS: &'static [Shape];

    fn of(said: Said<'a, '_>) -> Self;

    /// Reads one by its type, for a computer. A device has its row in a table.
    fn read(bytes: &'a [u8]) -> Result<Self, Broken> {
        let inner =
            Self::FIELDS.iter().find_map(|field| if let Shape::Message(inner) = field { Some(*inner) } else { None });
        let forms: [Form; 2 * PLACES] = forms(&[Self::FIELDS, inner.unwrap_or_default()]);
        let mut places = Places::EMPTY;
        places.read(bytes, bytes, &forms)?;
        Ok(Self::of(Said { message: bytes, places: &places }))
    }
}

/// One of some numbers that have names.
pub trait Choice {
    /// That of 0 when no name has this number.
    fn of(number: u32) -> Self;
}

/// What reads the fields of a request where the table of all of them is. It goes with the request, so that a part of an area
/// has none of its own.
#[derive(Clone, Copy)]
pub struct Reader(fn(&mut Places, Operation, &[u8]) -> Result<(), Broken>);

impl Reader {
    pub(crate) const HERE: Self = Self(|places, operation, bytes| places.read_request(operation, bytes, bytes));

    pub(crate) fn read(self, operation: Operation, bytes: &[u8]) -> Result<Places, Broken> {
        let mut places = Places::EMPTY;
        (self.0)(&mut places, operation, bytes)?;
        Ok(places)
    }
}

/// It says nothing about the message.
impl PartialEq for Reader {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Reader {}

impl core::fmt::Debug for Reader {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        to.write_str("Reader")
    }
}
