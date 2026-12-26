// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::wire::{Bad, Crosses, Reader, Writer};

/// Several values of one kind in a message. Whoever wrote it has them in a row, and whoever reads it finds them among its
/// bytes, so neither needs room for a second copy.
#[derive(Clone, Copy)]
pub struct Many<'a, T>(Form<'a, T>);

#[derive(Clone, Copy)]
enum Form<'a, T> {
    Row(&'a [T]),
    /// All of them were read once, so they make sense.
    Bytes {
        count: u16,
        bytes: &'a [u8],
    },
}

impl<'a, T: Crosses<'a> + Copy> Many<'a, T> {
    pub const fn new(row: &'a [T]) -> Self {
        Self(Form::Row(row))
    }

    pub const fn count(&self) -> usize {
        match self.0 {
            Form::Row(row) => row.len(),
            Form::Bytes { count, .. } => count as usize,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = T> + use<'a, T> {
        let (row, bytes) = match self.0 {
            Form::Row(row) => (row, &[][..]),
            Form::Bytes { bytes, .. } => (&[][..], bytes),
        };
        let mut from = Reader::new(bytes);
        row.iter().copied().chain(core::iter::from_fn(move || from.take().ok()))
    }

    /// Puts them in a row again. None when there are more than it has room for.
    pub fn collect<'t>(&self, into: &'t mut [T]) -> Option<&'t mut [T]> {
        let into = into.get_mut(..self.count())?;
        into.iter_mut().zip(self.iter()).for_each(|(place, value)| *place = value);
        Some(into)
    }
}

impl<'a, T: Crosses<'a> + Copy> Crosses<'a> for Many<'a, T> {
    fn write(&self, to: &mut Writer<'_>) {
        let Ok(count) = u16::try_from(self.count()) else { return to.refuse() };
        to.put(count);
        self.iter().for_each(|value| value.write(to));
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let count = from.take::<u16>()?;
        let all = from.rest();
        (0..count).try_for_each(|_| from.take::<T>().map(drop))?;
        let bytes = all.get(..all.len() - from.rest().len()).ok_or(Bad)?;
        Ok(Self(Form::Bytes { count, bytes }))
    }
}

impl<'a, T: Crosses<'a> + Copy + PartialEq> PartialEq for Many<'a, T> {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl<'a, T: Crosses<'a> + Copy + Eq> Eq for Many<'a, T> {}

impl<'a, T: Crosses<'a> + Copy + fmt::Debug> fmt::Debug for Many<'a, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
