// SPDX-License-Identifier: GPL-3.0-only

//! The bytes of protobuf. The generated types say which field has which number, and everything that is the same for all of
//! them is here once: a message is read and written through a `dyn`, so another message costs its fields and nothing else.

use core::{fmt, iter::from_fn};

/// Why bytes are not a message that we can use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// They are not protobuf, or a field has another type than ours.
    Wire,
    /// The message is whole, and a value in it is not one that the definition has.
    Value,
}

/// What a field carries. The text and the bytes are those of the frame.
#[derive(Clone, Copy)]
pub enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    /// A number that always takes four bytes, or eight. No message of ours has one, but those of others do. A `float` is the
    /// first of them, by its bits, and a `double` the second.
    Fixed32(u32),
    Fixed64(u64),
}

/// What a field of a message has to be, for what reads many messages by a table and not by their types.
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

impl<'a> Value<'a> {
    pub fn number(self) -> Result<u64, Broken> {
        match self {
            Self::Number(number) => Ok(number),
            _ => Err(Broken::Wire),
        }
    }

    pub fn uint32(self) -> Result<u32, Broken> {
        u32::try_from(self.number()?).map_err(|_| Broken::Value)
    }

    pub fn int32(self) -> Result<i32, Broken> {
        // A negative one travels as 64 bits.
        i32::try_from(self.number()?.cast_signed()).map_err(|_| Broken::Value)
    }

    /// A `sint32` or a `sint64`, where a small number takes few bytes on both sides of zero.
    pub fn signed(self) -> Result<i64, Broken> {
        let number = self.number()?;
        Ok((number >> 1).cast_signed() ^ -(number & 1).cast_signed())
    }

    pub fn fixed32(self) -> Result<u32, Broken> {
        match self {
            Self::Fixed32(number) => Ok(number),
            _ => Err(Broken::Wire),
        }
    }

    pub fn fixed64(self) -> Result<u64, Broken> {
        match self {
            Self::Fixed64(number) => Ok(number),
            _ => Err(Broken::Wire),
        }
    }

    pub fn bytes(self, most: usize) -> Result<&'a [u8], Broken> {
        match self {
            Self::Bytes(bytes) if bytes.len() <= most => Ok(bytes),
            Self::Bytes(_) => Err(Broken::Value),
            _ => Err(Broken::Wire),
        }
    }

    pub fn text(self, most: usize) -> Result<&'a str, Broken> {
        core::str::from_utf8(self.bytes(most)?).map_err(|_| Broken::Value)
    }

    /// A message that has no fields, or none that we know.
    pub fn nothing(self) -> Result<(), Broken> {
        self.bytes(usize::MAX).map(|_| ())
    }
}

/// Where a field goes, and which value it takes. A message says only this of each field, and [`read`] does the rest once
/// for all of them.
pub enum Slot<'s, 'a> {
    /// A field that we do not know. It is left out.
    Unknown,
    /// A message without fields. That it is there says it all.
    Nothing,
    Uint32(&'s mut u32),
    Int32(&'s mut i32),
    Bool(&'s mut bool),
    /// With the most bytes that it may have.
    Text(&'s mut &'a str, usize),
    Bytes(&'s mut &'a [u8], usize),
    Choice(&'s mut dyn Choice),
    Message(&'s mut dyn Read<'a>),
}

/// One of a few, by its number.
pub trait Choice {
    fn choose(&mut self, value: Value<'_>) -> Result<(), Broken>;
}

impl<C: for<'v> TryFrom<Value<'v>, Error = Broken>> Choice for C {
    fn choose(&mut self, value: Value<'_>) -> Result<(), Broken> {
        *self = value.try_into()?;
        Ok(())
    }
}

/// A message that says where each of its fields goes, by the number.
pub trait Read<'a> {
    fn slot(&mut self, number: u32) -> Slot<'_, 'a>;
}

/// Reads the fields of a message into it, in any order. When a field comes twice the last one counts.
pub fn read<'a>(bytes: &'a [u8], message: &mut (dyn Read<'a> + '_)) -> Result<(), Broken> {
    for field in fields(bytes) {
        let (number, value) = field?;
        match message.slot(number) {
            Slot::Unknown => {}
            Slot::Nothing => value.nothing()?,
            Slot::Uint32(to) => *to = value.uint32()?,
            Slot::Int32(to) => *to = value.int32()?,
            Slot::Bool(to) => *to = value.number()? != 0,
            Slot::Text(to, most) => *to = value.text(most)?,
            Slot::Bytes(to, most) => *to = value.bytes(most)?,
            Slot::Choice(to) => to.choose(value)?,
            Slot::Message(to) => read(value.bytes(usize::MAX)?, to)?,
        }
    }
    Ok(())
}

/// [`read`] of the program that took the message, which goes with it: a part of an area calls that, and has none of its own.
#[derive(Clone, Copy)]
pub struct Reader(for<'a, 'm> fn(&'a [u8], &'m mut (dyn Read<'a> + 'm)) -> Result<(), Broken>);

impl Reader {
    pub(crate) const HERE: Self = Self(read);

    pub(crate) fn read<'a>(self, bytes: &'a [u8], message: &mut (dyn Read<'a> + '_)) -> Result<(), Broken> {
        (self.0)(bytes, message)
    }
}

/// It says nothing about the message.
impl PartialEq for Reader {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Reader {}

impl fmt::Debug for Reader {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str("Reader")
    }
}

/// The fields of a message as they come, for one that is not made from a definition. Nothing comes after what is broken.
pub fn fields(mut bytes: &[u8]) -> impl Iterator<Item = Result<(u32, Value<'_>), Broken>> {
    from_fn(move || {
        if bytes.is_empty() {
            return None;
        }
        let field = key(&mut bytes).and_then(|(number, kind)| Ok((number, value(&mut bytes, kind)?)));
        if field.is_err() {
            bytes = &[];
        }
        Some(field)
    })
}

/// The number of the next field, and which kind of value comes after it.
pub fn key(bytes: &mut &[u8]) -> Result<(u32, u8), Broken> {
    let key = varint(bytes)?;
    let number = u32::try_from(key >> 3).ok().filter(|number| *number != 0).ok_or(Broken::Wire)?;
    Ok((number, key as u8 & 7))
}

pub fn value<'a>(bytes: &mut &'a [u8], kind: u8) -> Result<Value<'a>, Broken> {
    Ok(match kind {
        0 => Value::Number(varint(bytes)?),
        1 => Value::Fixed64(u64::from_le_bytes(array(bytes)?)),
        2 => {
            let length = usize::try_from(varint(bytes)?).map_err(|_| Broken::Wire)?;
            Value::Bytes(take(bytes, length)?)
        }
        5 => Value::Fixed32(u32::from_le_bytes(array(bytes)?)),
        _ => return Err(Broken::Wire),
    })
}

fn take<'a>(bytes: &mut &'a [u8], length: usize) -> Result<&'a [u8], Broken> {
    let (taken, rest) = bytes.split_at_checked(length).ok_or(Broken::Wire)?;
    *bytes = rest;
    Ok(taken)
}

fn array<const LENGTH: usize>(bytes: &mut &[u8]) -> Result<[u8; LENGTH], Broken> {
    let (taken, rest) = bytes.split_first_chunk().ok_or(Broken::Wire)?;
    *bytes = rest;
    Ok(*taken)
}

fn varint(bytes: &mut &[u8]) -> Result<u64, Broken> {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let byte = take(bytes, 1)?[0];
        number |= u64::from(byte & 0x7F) << shift;
        if byte < 0x80 {
            return Ok(number);
        }
    }
    Err(Broken::Wire)
}

/// A message that can write its fields, in the order of their numbers.
pub trait Write {
    fn write(&self, to: &mut Writer<'_>);
}

/// Writes fields into a buffer. A field that has the value of an empty one is left out, as proto3 asks.
///
/// When the buffer ends, the rest is dropped and [`Writer::finish`] says so, so no field has to look.
pub struct Writer<'b> {
    buffer: &'b mut [u8],
    length: usize,
    is_full: bool,
    /// How the program that made the writer puts a field in it. A part that writes its message into it has no code of its
    /// own for that, as with [`Reader`].
    put_field: fn(&mut Self, u32, Field<'_>),
}

/// What a field is written from.
enum Field<'f> {
    Value(Value<'f>),
    Message(&'f dyn Write),
}

impl<'b> Writer<'b> {
    pub fn new(buffer: &'b mut [u8]) -> Self {
        Self { buffer, length: 0, is_full: false, put_field: Self::put_field }
    }

    /// How many bytes it took, if all of it fit.
    pub fn finish(self) -> Option<usize> {
        (!self.is_full).then_some(self.length)
    }

    /// Each of these gives the writer back for the next field.
    pub fn number(&mut self, field: u32, number: u64) -> &mut Self {
        if number == 0 { self } else { self.field(field, Value::Number(number)) }
    }

    pub fn uint32(&mut self, field: u32, number: u32) -> &mut Self {
        self.number(field, number.into())
    }

    /// One that says whether it is there, so a zero is written too.
    pub fn optional(&mut self, field: u32, number: Option<u32>) -> &mut Self {
        match number {
            Some(number) => self.field(field, Value::Number(number.into())),
            None => self,
        }
    }

    pub fn int32(&mut self, field: u32, number: i32) -> &mut Self {
        self.number(field, i64::from(number).cast_unsigned())
    }

    /// A `sint32` or a `sint64`.
    pub fn signed(&mut self, field: u32, number: i64) -> &mut Self {
        self.number(field, (number << 1 ^ number >> 63).cast_unsigned())
    }

    pub fn fixed32(&mut self, field: u32, number: u32) -> &mut Self {
        if number == 0 { self } else { self.field(field, Value::Fixed32(number)) }
    }

    pub fn fixed64(&mut self, field: u32, number: u64) -> &mut Self {
        if number == 0 { self } else { self.field(field, Value::Fixed64(number)) }
    }

    /// One with more bytes than `most` is cut between two letters, so what the definitions allow always fits.
    pub fn text(&mut self, field: u32, text: &str, most: usize) -> &mut Self {
        self.bytes(field, &text.as_bytes()[..text.floor_char_boundary(most)])
    }

    pub fn bytes(&mut self, field: u32, bytes: &[u8]) -> &mut Self {
        if bytes.is_empty() { self } else { self.field(field, Value::Bytes(bytes)) }
    }

    /// Writes a message inside this one, also when all of it is empty: that it is there says something.
    pub fn message(&mut self, field: u32, message: &dyn Write) -> &mut Self {
        (self.put_field)(self, field, Field::Message(message));
        self
    }

    fn field(&mut self, field: u32, value: Value<'_>) -> &mut Self {
        (self.put_field)(self, field, Field::Value(value));
        self
    }

    /// Writes the number of a field with the kind of its value, and the value.
    fn put_field(&mut self, field: u32, from: Field<'_>) {
        match from {
            Field::Value(Value::Number(number)) => _ = self.begin(field, 0).varint(number),
            Field::Value(Value::Fixed64(number)) => _ = self.begin(field, 1).put(&number.to_le_bytes()),
            Field::Value(Value::Bytes(bytes)) => _ = self.begin(field, 2).varint(bytes.len() as u64).put(bytes),
            Field::Value(Value::Fixed32(number)) => _ = self.begin(field, 5).put(&number.to_le_bytes()),
            Field::Message(message) => self.begin(field, 2).sized(message),
        }
    }

    fn begin(&mut self, field: u32, kind: u64) -> &mut Self {
        self.varint(u64::from(field) << 3 | kind)
    }

    /// Writes the length of a message, and the message.
    pub fn sized(&mut self, message: &dyn Write) {
        let at = self.start();
        message.write(self);
        self.close(at);
    }

    /// Starts a message inside this one. What is written from here on is of that, until [`Writer::close`] hears what this
    /// gave.
    pub fn open(&mut self, field: u32) -> usize {
        self.begin(field, 2).start()
    }

    /// Almost every message is shorter than 128 bytes, so its length has one byte. A longer one is moved to make room.
    pub(crate) fn start(&mut self) -> usize {
        self.put(&[0]);
        self.length
    }

    pub fn close(&mut self, from: usize) {
        let length = self.length - from;
        let more = varint_length(length) - 1;
        if self.is_full || self.length + more > self.buffer.len() {
            self.is_full = true;
            return;
        }
        self.buffer.copy_within(from..self.length, from + more);
        self.length = from - 1;
        self.varint(length as u64);
        self.length += length;
    }

    fn varint(&mut self, mut number: u64) -> &mut Self {
        while number >= 0x80 {
            self.put(&[number as u8 | 0x80]);
            number >>= 7;
        }
        self.put(&[number as u8])
    }

    fn put(&mut self, bytes: &[u8]) -> &mut Self {
        match self.buffer.get_mut(self.length..self.length + bytes.len()) {
            Some(room) if !self.is_full => {
                room.copy_from_slice(bytes);
                self.length += bytes.len();
            }
            _ => self.is_full = true,
        }
        self
    }
}

/// An answer and what writes it. Each area has its own messages, and only it knows how they are written, so what carries
/// them to a program has no code for any.
#[derive(Clone, Copy)]
pub struct Written<M> {
    pub message: M,
    write: fn(&M, &mut Writer<'_>),
}

impl<M> Written<M> {
    pub(crate) const fn new(message: M, write: fn(&M, &mut Writer<'_>)) -> Self {
        Self { message, write }
    }
}

/// Nothing, which nobody has to write.
impl<M: Default> Default for Written<M> {
    fn default() -> Self {
        Self::new(M::default(), |_, _| {})
    }
}

impl<M> Write for Written<M> {
    fn write(&self, to: &mut Writer<'_>) {
        (self.write)(&self.message, to);
    }
}

impl<M: fmt::Debug> fmt::Debug for Written<M> {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message.fmt(to)
    }
}

impl<M: PartialEq> PartialEq for Written<M> {
    fn eq(&self, other: &Self) -> bool {
        self.message == other.message
    }
}

impl<M: Eq> Eq for Written<M> {}

/// A message with no fields.
pub(crate) struct Nothing;

impl Write for Nothing {
    fn write(&self, _: &mut Writer<'_>) {}
}

/// A message that was written before, as its bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept<'a>(pub &'a [u8]);

impl Write for Kept<'_> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }
}

/// How many bytes a number takes.
pub(crate) const fn varint_length(number: usize) -> usize {
    (usize::BITS - (number | 1).leading_zeros()).div_ceil(7) as usize
}
