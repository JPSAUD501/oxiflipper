// SPDX-License-Identifier: GPL-3.0-only

//! The file that keeps one signal. Momentum's app opens it only with all of the [`KEYS`] there, in this order, and none
//! of them empty. It takes one space for a unit that is not there.

use core::fmt::{self, Write};

use oxiflipper_files::{Data, Error, Fault, Items, Line, Part, Value, header};

use crate::{Bits, Id, Number, Order, Signal, Word};

pub const ENDS: &str = ".txt";

pub const KEYS: [&str; 11] = [
    "SignalName",
    "CanID",
    "StartBit",
    "BitLength",
    "Endianness",
    "Signedness",
    "Offset",
    "Scalar",
    "Unit",
    "Min",
    "Max",
];

/// All lines of the file, for a [`Writer`](oxiflipper_files::Writer).
pub fn lines(signal: &Signal) -> impl Iterator<Item = Line<'_>> {
    let fields = KEYS.into_iter().enumerate().map(|(at, key)| Line::Field(key, Data::Item(signal, at)));
    header("DBC_SIGNAL", 1).into_iter().chain(fields)
}

/// The values, in the order of the [`KEYS`].
impl Items for Signal {
    fn count(&self) -> usize {
        KEYS.len()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        match at {
            0 => one_line(self.name.as_str(), out),
            1 => write!(out, "{}", self.id),
            2 => write!(out, "{}", self.bits.start()),
            3 => write!(out, "{}", self.bits.length()),
            4 => out.write_str(if self.bits.order() == Order::Little { "l" } else { "b" }),
            5 => out.write_str(if self.is_signed { "s" } else { "u" }),
            6 => write!(out, "{}", self.offset),
            7 => write!(out, "{}", self.factor),
            8 if self.unit.is_empty() => out.write_str(" "),
            8 => one_line(self.unit.as_str(), out),
            9 => write!(out, "{}", self.least),
            _ => write!(out, "{}", self.most),
        }
    }
}

/// So that no name writes a line of its own.
fn one_line(text: &str, out: &mut dyn Write) -> fmt::Result {
    text.chars().try_for_each(|letter| out.write_char(if letter.is_control() { ' ' } else { letter }))
}

/// Takes the lines of a file and gives the signal at the end. Of a key that is there twice the first one counts.
#[derive(Default)]
pub struct SignalReader {
    name: Option<Word>,
    id: Option<Id>,
    start: Option<u8>,
    length: Option<u8>,
    order: Option<Order>,
    is_signed: Option<bool>,
    offset: Option<Number>,
    factor: Option<Number>,
    unit: Option<Word>,
    least: Option<Number>,
    most: Option<Number>,
    last_line: u32,
}

impl SignalReader {
    /// `Filetype` and `Version` say nothing here, because Momentum's app does not look at them either.
    pub fn read(&mut self, part: &Part<'_>) -> Result<(), Error> {
        self.last_line = part.place.line;
        let Some(field) = part.field else { return Ok(()) };
        let value = field.value;
        match field.key {
            "SignalName" => put(&mut self.name, value, |text| Ok(Word::cut(text))),
            "CanID" => put(&mut self.id, value, |text| {
                let is_hex = text.starts_with("0x") || text.starts_with("0X");
                if is_hex { Id::from_hex(text) } else { Id::from_dbc(text) }
            }),
            "StartBit" => put(&mut self.start, value, small),
            "BitLength" => put(&mut self.length, value, small),
            // The first letter says it all. A 1 is big here, and little in a `.dbc` file.
            "Endianness" => put(&mut self.order, value, |text| match text.as_bytes().first() {
                Some(b'0' | b'l' | b'L') => Ok(Order::Little),
                Some(b'1' | b'b' | b'B' | b'm' | b'M') => Ok(Order::Big),
                _ => Err(Fault::Unknown),
            }),
            "Signedness" => put(&mut self.is_signed, value, |text| match text.as_bytes().first() {
                Some(b'1' | b's' | b'S' | b'-') => Ok(true),
                Some(b'0' | b'u' | b'U' | b'+') => Ok(false),
                _ => Err(Fault::Unknown),
            }),
            "Offset" => put(&mut self.offset, value, str::parse),
            "Scalar" => put(&mut self.factor, value, str::parse),
            "Unit" => put(&mut self.unit, value, |text| Ok(Word::cut(text))),
            "Min" => put(&mut self.least, value, str::parse),
            "Max" => put(&mut self.most, value, str::parse),
            _ => Ok(()),
        }
    }

    pub fn finish(self) -> Result<Signal, Error> {
        let error = |fault| Error { line: self.last_line, fault };
        let missing = |key| error(Fault::Missing(key));
        let start = self.start.ok_or_else(|| missing("StartBit"))?;
        let length = self.length.ok_or_else(|| missing("BitLength"))?;
        let order = self.order.ok_or_else(|| missing("Endianness"))?;
        Ok(Signal {
            name: self.name.filter(|name| !name.is_empty()).ok_or_else(|| missing("SignalName"))?,
            id: self.id.ok_or_else(|| missing("CanID"))?,
            bits: Bits::new(start, length, order).ok_or_else(|| error(Fault::OutOfRange))?,
            is_signed: self.is_signed.ok_or_else(|| missing("Signedness"))?,
            factor: self.factor.ok_or_else(|| missing("Scalar"))?,
            offset: self.offset.ok_or_else(|| missing("Offset"))?,
            // Without these the value is still right.
            unit: self.unit.unwrap_or_default(),
            least: self.least.unwrap_or_default(),
            most: self.most.unwrap_or_default(),
        })
    }
}

fn put<T>(place: &mut Option<T>, value: Value<'_>, read: impl Fn(&str) -> Result<T, Fault>) -> Result<(), Error> {
    if place.is_none() {
        *place = Some(read(value.text()?.trim()).map_err(|fault| value.error(fault))?);
    }
    Ok(())
}

fn small(text: &str) -> Result<u8, Fault> {
    if text.is_empty() || !text.bytes().all(|digit| digit.is_ascii_digit()) {
        return Err(Fault::NotNumber);
    }
    text.parse().map_err(|_| Fault::OutOfRange)
}
