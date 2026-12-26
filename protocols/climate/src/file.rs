// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;

use oxiflipper_files::{Error, Fault, Header, Kind, Line, Part, Value, header};

/// Every maker's app calls its file this, so the file does not say which maker it is of. Its folder does.
const KINDS: &[Kind<()>] = &[Kind { name: "AC Remote", versions: 1..=1, kind: () }];

/// Reads the settings that a remote kept, line by line: `Reader::<midea::Remote>::new()`.
#[derive(Debug)]
pub struct Reader<R> {
    header: Header<()>,
    fields: Fields,
    remote: PhantomData<R>,
}

/// A remote that is kept in a file.
pub trait Kept: Sized {
    /// The name of every field, and how its value is read.
    const FIELDS: &'static [(&'static str, Read)];

    fn of(fields: &Fields) -> Result<Self, Error>;
}

/// Makes a number of a value.
pub type Read = fn(Value<'_>) -> Result<u32, Error>;

/// What the file has so far.
#[derive(Debug)]
pub struct Fields {
    found: [Option<Found>; Self::MOST],
    last_line: u32,
}

#[derive(Clone, Copy, Debug)]
struct Found {
    key: &'static str,
    number: u32,
    line: u32,
}

impl<R: Kept> Default for Reader<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Kept> Reader<R> {
    pub const fn new() -> Self {
        const { assert!(R::FIELDS.len() <= Fields::MOST) };
        let fields = Fields { found: [None; Fields::MOST], last_line: 1 };
        Self { header: Header::new(KINDS), fields, remote: PhantomData }
    }

    /// A key that is there twice counts the first time.
    pub fn read(&mut self, part: &Part<'_>) -> Result<(), Error> {
        self.fields.last_line = part.place.line;
        self.header.read(part)?;
        let Some(field) = part.field.filter(|_| self.header.missing().is_none()) else { return Ok(()) };
        let known = R::FIELDS.iter().zip(&mut self.fields.found).find(|((key, _), _)| *key == field.key);
        if let Some(((key, read), found @ None)) = known {
            *found = Some(Found { key, number: read(field.value)?, line: part.place.line });
        }
        Ok(())
    }

    /// The remote, once the file is over.
    pub fn finish(&self) -> Result<R, Error> {
        match self.header.missing() {
            Some(fault) => Err(Error { line: self.fields.last_line, fault }),
            None => R::of(&self.fields),
        }
    }
}

impl Fields {
    /// Hitachi's has the most.
    const MOST: usize = 15;

    /// The value of a field, if `read` knows its number.
    pub(crate) fn get<T>(&self, key: &'static str, read: impl FnOnce(u32) -> Option<T>) -> Result<T, Error> {
        let found = self.found.iter().flatten().find(|found| found.key == key);
        let found = found.ok_or(Error { line: self.last_line, fault: Fault::Missing(key) })?;
        read(found.number).ok_or(Error { line: found.line, fault: Fault::OutOfRange })
    }
}

/// The first lines of a file. The empty comment is Momentum's.
pub(crate) const fn first_lines() -> [Line<'static>; 3] {
    let [kind, version] = header(KINDS[0].name, 1);
    [kind, version, Line::Comment("")]
}

pub(crate) fn number(value: Value<'_>) -> Result<u32, Error> {
    value.numbers().one()
}

pub(crate) fn switch(value: Value<'_>) -> Result<u32, Error> {
    value.switches().one().map(u32::from)
}

pub(crate) const fn yes_or_no(number: u32) -> Option<bool> {
    match number {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}
