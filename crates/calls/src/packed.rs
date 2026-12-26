// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;

use crate::wire::{Bad, Crosses, Reader, Writer};

/// The end of a message, which only whoever needs it reads. So an app that uses no hardware has nothing of it in its
/// program, though it reads and writes the messages that can have it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packed<'a, T> {
    bytes: &'a [u8],
    what: PhantomData<T>,
}

impl<T> Packed<'_, T> {
    /// For whoever writes the rest right behind it.
    pub(crate) const NOTHING: Self = Self { bytes: &[], what: PhantomData };
}

impl<'a, T: Crosses<'a>> Packed<'a, T> {
    /// None when it does not fit.
    pub fn new(value: T, room: &'a mut [u8]) -> Option<Self> {
        let mut to = Writer::new(room);
        value.write(&mut to);
        let length = to.finish()?;
        Some(Self { bytes: room.get(..length)?, what: PhantomData })
    }

    pub fn open(&self) -> Result<T, Bad> {
        let mut from = Reader::new(self.bytes);
        let value = from.take()?;
        from.finish()?;
        Ok(value)
    }
}

impl<'a, T> Crosses<'a> for Packed<'a, T> {
    fn write(&self, to: &mut Writer<'_>) {
        to.raw(self.bytes);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        Ok(Self { bytes: from.raw(from.rest().len())?, what: PhantomData })
    }
}
