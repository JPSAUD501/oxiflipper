// SPDX-License-Identifier: GPL-3.0-only

//! What sees the bytes of a buffer as numbers: the typed arrays, and `DataView`.
//!
//! A view has its buffer, an object for its fields, the byte that it starts at, and how many elements it has. Its kind is
//! the detail of the block, and a kind is the place of its [`Word`] among those that make views.

use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::{Shape, WORD};
use crate::number;
use crate::object::{ARRAY_HEAD, PIECE};
use crate::value::{Kind, Value};
use crate::word::Word;

const CLAMPED: u8 = 2;
const FLOAT32: u8 = 7;
const FLOAT64: u8 = 8;
const DATA_VIEW: u8 = 9;
/// The bytes of an element of each kind.
const SIZES: [u8; 10] = [1, 1, 1, 2, 2, 4, 4, 4, 8, 1];

pub(crate) fn size_of(kind: u8) -> usize {
    SIZES.get(kind as usize).copied().unwrap_or(1) as usize
}

/// Whether a view of a kind keeps the lowest bits of a whole number.
fn keeps_bits(kind: u8) -> bool {
    kind < FLOAT32 && kind != CLAMPED
}

/// What a view of a kind keeps of a number.
fn bits_of(kind: u8, number: f64) -> u64 {
    match kind {
        CLAMPED => {
            let whole = number::whole(number).clamp(0, 255);
            let rest = number - whole as f64;
            // The middle goes to the even one.
            let is_up = whole < 255 && (rest > 0.5 || rest == 0.5 && whole & 1 == 1);
            (whole + is_up as i64) as u64
        }
        FLOAT32 => (number as f32).to_bits() as u64,
        FLOAT64 => number.to_bits(),
        _ => number::low_bits(number) as u64,
    }
}

#[derive(Clone, Copy)]
pub(crate) struct View {
    pub kind: u8,
    pub buffer: Value,
    /// In bytes.
    pub offset: usize,
    /// In elements.
    pub length: usize,
}

pub(crate) enum Element {
    Whole(i64),
    Float(f64),
}

impl Element {
    fn new(kind: u8, bits: u64) -> Self {
        let unused = 64 - 8 * size_of(kind);
        match kind {
            FLOAT32 => Self::Float(f32::from_bits(bits as u32) as f64),
            FLOAT64 => Self::Float(f64::from_bits(bits)),
            1 | 4 | 6 => Self::Whole((bits << unused) as i64 >> unused),
            _ => Self::Whole(bits as i64),
        }
    }
}

impl Machine<'_> {
    pub fn new_view(&mut self, view: View) -> Result<Value, Raised> {
        let block = self.memory.allocate(Shape::View, 4 * WORD)?;
        self.memory.set_detail(block, view.kind);
        self.seat(block, view);
        Ok(Value::block(block))
    }

    /// A typed array of a kind that sees all of a buffer.
    pub fn view_all(&mut self, buffer: Value, maker: Word) -> Result<Value, Raised> {
        let kind = maker.view().unwrap_or(0);
        self.new_view(View { kind, buffer, offset: 0, length: self.bytes(buffer).len() / size_of(kind) })
    }

    /// Gives a view of the same kind another buffer.
    fn seat(&mut self, block: u16, view: View) {
        self.memory.set(block, 0, view.buffer);
        self.memory.set(block, 2, Value::int(view.offset as i32));
        self.memory.set(block, 3, Value::int(view.length as i32));
    }

    /// Lets a typed array see all of a buffer.
    pub fn seat_all(&mut self, value: Value, buffer: Value) {
        if let (Some(view), Some(block)) = (self.view(value), value.as_block()) {
            let length = self.bytes(buffer).len() / size_of(view.kind);
            self.seat(block, View { buffer, offset: 0, length, ..view });
        }
    }

    pub fn view(&self, value: Value) -> Option<View> {
        let block = self.block_of(value, Shape::View)?;
        let number = |index| self.memory.get(block, index).as_int().map(|number| number as usize);
        let (kind, buffer) = (self.memory.detail(block), self.memory.get(block, 0));
        Some(View { kind, buffer, offset: number(2)?, length: number(3)? })
    }

    /// The elements of a typed array.
    pub fn view_length(&self, value: Value) -> Option<usize> {
        self.view(value).filter(|view| view.kind != DATA_VIEW).map(|view| view.length)
    }

    /// The bytes of a buffer, or those of it that a view sees.
    pub fn bytes(&self, value: Value) -> &[u8] {
        let Some(view) = self.view(value) else {
            return self.block_of(value, Shape::Buffer).map_or(&[], |buffer| self.memory.bytes(buffer));
        };
        let end = view.offset + view.length * size_of(view.kind);
        view.buffer.as_block().and_then(|buffer| self.memory.bytes(buffer).get(view.offset..end)).unwrap_or_default()
    }

    /// The number of a kind that starts at a byte of a view, if it fits in there.
    fn number_at(&self, view: Value, kind: u8, at: usize, is_reversed: bool) -> Option<Element> {
        let size = size_of(kind);
        let mut bytes = [0; 8];
        bytes.get_mut(..size)?.copy_from_slice(self.bytes(view).get(at..at.checked_add(size)?)?);
        let bits = u64::from_le_bytes(bytes);
        Some(Element::new(kind, if is_reversed { bits.swap_bytes() >> (64 - 8 * size) } else { bits }))
    }

    /// Writes one, and says whether it fits in there.
    fn write_at(&mut self, value: Value, kind: u8, at: usize, bits: u64, is_reversed: bool) -> bool {
        let size = size_of(kind);
        let is_there = at.checked_add(size).is_some_and(|end| end <= self.bytes(value).len());
        if let Some(view) = self.view(value).filter(|_| is_there)
            && let Some(buffer) = view.buffer.as_block()
        {
            let bits = if is_reversed { bits.swap_bytes() >> (64 - 8 * size) } else { bits };
            let start = self.memory.span(buffer).start + view.offset + at;
            self.memory.write(start, bits.to_le_bytes().get(..size).unwrap_or_default());
        }
        is_there
    }

    /// An element of a typed array, if it has that.
    pub fn view_element(&self, value: Value, index: usize) -> Option<Element> {
        let kind = self.view(value).filter(|view| view.kind != DATA_VIEW)?.kind;
        self.number_at(value, kind, index.checked_mul(size_of(kind))?, false)
    }

    pub fn new_element(&mut self, element: Element) -> Result<Value, Raised> {
        match element {
            Element::Whole(number) => self.new_whole(number),
            Element::Float(number) => self.new_number(number),
        }
    }

    /// What a view of a kind keeps of a plain value.
    pub fn view_bits(&self, kind: u8, value: Value) -> Result<u64, Raised> {
        Ok(match value.as_int() {
            Some(number) if keeps_bits(kind) => number as u64,
            _ => bits_of(kind, self.to_number(value)?),
        })
    }

    /// Writes a plain value into a typed array, if it has this element.
    pub fn set_view_element(&mut self, value: Value, index: Option<usize>, new: Value) -> Result<(), Raised> {
        let kind = self.view(value).map_or(0, |view| view.kind);
        let bits = self.view_bits(kind, new)?;
        if let Some(at) = index.and_then(|index| index.checked_mul(size_of(kind))) {
            self.write_at(value, kind, at, bits, false);
        }
        Ok(())
    }

    /// Writes the elements of a list or of another view into a typed array, from one on. It stops at one that is no number
    /// yet, and says whether it wrote them all.
    pub fn write_elements(&mut self, view: Value, from: Value, first: usize) -> Result<bool, Raised> {
        let Some(View { kind, buffer, offset, length }) = self.view(view) else { return Ok(false) };
        let Some(count) = self.array_length(from).or(self.view_length(from)) else { return Ok(false) };
        let (list, size) = (self.block_of(from, Shape::Array).unwrap_or(0), size_of(kind));
        let count = count.min(length.saturating_sub(first));
        // Nothing moves within a turn.
        let start_of = |buffer: Value| self.memory.span(buffer.as_block().unwrap_or(0)).start;
        let to = start_of(buffer) + offset + first * size;
        let numbers = self.view(from).map(|from| (from.kind, start_of(from.buffer) + from.offset));
        if let Some((_, start)) = numbers.filter(|(from, _)| *from == kind) {
            self.memory.copy(start..start + count * size, to)?;
            return Ok(true);
        }
        if let Some(all) = self.memory.task.finished() {
            return Ok(all == Value::TRUE);
        }
        while self.memory.task.at() < count {
            let at = self.memory.task.at();
            let end = count.min(at + PIECE);
            for index in at..end {
                let bits = if let Some((from, start)) = numbers {
                    let (size, mut bytes) = (size_of(from), [0; 8]);
                    let start = start + index * size;
                    let old = self.memory.at(start..start + size);
                    bytes.iter_mut().zip(old).for_each(|(place, byte)| *place = *byte);
                    match Element::new(from, u64::from_le_bytes(bytes)) {
                        Element::Whole(number) if keeps_bits(kind) => number as u64,
                        Element::Whole(number) => bits_of(kind, number as f64),
                        Element::Float(number) => bits_of(kind, number),
                    }
                } else {
                    let value = self.memory.get(list, ARRAY_HEAD + index);
                    if !matches!(self.kind(value), Kind::Number | Kind::Boolean | Kind::Null | Kind::Undefined) {
                        self.memory.task.finish(Value::FALSE);
                        return Ok(false);
                    }
                    self.view_bits(kind, value)?
                };
                self.memory.write(to + index * size, bits.to_le_bytes().get(..size).unwrap_or_default());
            }
            self.memory.add_work(6 * (end - at));
            self.memory.task.go_to(end)?;
        }
        self.memory.task.finish(Value::TRUE);
        Ok(true)
    }

    /// What `new Uint8Array(...)` and its kin make of their arguments. Some things only the library can put into it: then it
    /// is [unfilled](Machine::is_unfilled).
    pub fn make_view(&mut self, kind: u8, given: [Option<Value>; 3]) -> Result<Value, Raised> {
        let size = size_of(kind);
        let [source, offset, length] = given;
        let source = source.unwrap_or(Value::UNDEFINED);
        if self.kind(source) == Kind::Buffer {
            let offset = self.whole_of(offset)?.unwrap_or(0);
            let given = self.whole_of(length)?;
            let left = self.bytes(source).len() as i64 - offset;
            let (most, rest) = (left / size as i64, left % size as i64);
            let length = given.unwrap_or(most);
            let wrong = if offset < 0 || left < 0 || offset % size as i64 != 0 {
                1
            } else if length < 0 || length > most {
                2
            } else if given.is_none() && rest != 0 {
                0
            } else {
                return self.new_view(View { kind, buffer: source, offset: offset as usize, length: length as usize });
            };
            return Err(self.memory.raise(Fault::BadArgument(wrong)));
        }
        if kind == DATA_VIEW {
            let given = self.kind(source);
            return Err(self.memory.raise(Fault::WrongArgument { index: 0, wanted: Kind::Buffer, given }));
        }
        let is_plain = self.is_plain(source);
        let listed = self.array_length(source).or(self.view_length(source));
        let length = match listed {
            Some(length) => length,
            None if is_plain => self.size_from(source)?,
            None => 0,
        };
        if length > usize::from(u16::MAX) * WORD {
            return Err(self.memory.raise(Fault::Memory));
        }
        let buffer = self.new_buffer(length * size)?;
        let view = self.new_view(View { kind, buffer, offset: 0, length })?;
        let is_whole = if listed.is_some() { self.write_elements(view, source, 0)? } else { is_plain };
        self.is_unfilled = !is_whole;
        Ok(view)
    }

    fn whole_of(&self, value: Option<Value>) -> Result<Option<i64>, Raised> {
        value.map(|value| self.to_number(value).map(number::whole)).transpose()
    }

    /// The first argument, as a place or as how long something new is to be.
    pub fn size_from(&self, value: Value) -> Result<usize, Raised> {
        let size = number::whole(self.to_number(value)?);
        usize::try_from(size).map_err(|_| self.memory.raise(Fault::BadArgument(0)))
    }

    /// Reads a number of a kind from a `DataView`, or writes this one there. The library made numbers of both.
    pub fn look_at(
        &mut self,
        view: Value,
        at: Value,
        kind: u8,
        is_little: bool,
        new: Option<Value>,
    ) -> Result<Value, Raised> {
        if self.view(view).is_none_or(|view| view.kind != DATA_VIEW) {
            return Err(self.unknown(Value::known(Word::DataView), Fault::WrongObject));
        }
        let place = number::whole(self.number(at).unwrap_or(0.0));
        let at = usize::try_from(place).map_err(|_| self.memory.raise(Fault::BadArgument(0)))?;
        let is_there = match new {
            Some(new) => {
                let bits = bits_of(kind, self.number(new).unwrap_or(f64::NAN));
                self.write_at(view, kind, at, bits, !is_little)
            }
            None => match self.number_at(view, kind, at, !is_little) {
                Some(number) => return self.new_element(number),
                None => false,
            },
        };
        if is_there { Ok(Value::UNDEFINED) } else { Err(self.memory.raise(Fault::BadArgument(0))) }
    }
}
