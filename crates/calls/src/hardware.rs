// SPDX-License-Identifier: GPL-3.0-only

//! What all the hardware has in common when it crosses: who has what, why something is refused, and many of the same.

use core::fmt;

use oxiflipper_kit::{
    Ban, By, Ending, Lasts, Missing, Part, Refusal, Right,
    signal::{Carrier, Level, Pulse},
};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

crosses_as!(Part {
    0 => Infrared,
    1 => SubGhz,
    2 => Nfc,
    3 => Rfid,
    4 => ContactKey,
    5 => Usb,
    6 => Bluetooth,
    7 => Pins,
    8 => I2c,
    9 => Spi,
    10 => Serial,
    11 => OneWire,
    12 => Power,
    13 => Terminal,
    14 => Beacon,
    15 => Session,
});

crosses_as!(Refusal {
    0 => InUse(by),
    1 => Missing(missing),
    2 => NotAllowed(ban),
    3 => NotPossible,
    4 => Damaged,
    5 => Overloaded,
    6 => Broken,
    7 => Card(trouble),
    8 => File(trouble),
});

crosses_as!(By { 0 => App(part), 1 => Module, 2 => Other });

crosses_as!(Missing { 0 => Radio, 1 => Card, 2 => Computer, 3 => Chip, 4 => File, 5 => Memory, 6 => Driver });

crosses_as!(Ban { 0 => Right(right), 1 => Key, 2 => Person, 3 => Region, 4 => Locked, 5 => Airtime { minutes } });

crosses_as!(Right {
    0 => Keyboard,
    1 => AllFiles,
    2 => Write,
    3 => Pins,
    4 => Radio,
    5 => Card,
    6 => Internet,
    7 => Accessory,
    8 => Terminal,
    9 => Identity,
    10 => Remote,
});

crosses_as!(Ending { 0 => Whole, 1 => Stopped, 2 => Refused(refusal) });

crosses_as!(Lasts { 0 => Once, 1 => Times(times), 2 => WhileHeld, 3 => UntilStopped });

crosses_as!(Level { 0 => Low, 1 => High });

crosses_whole!(Carrier { frequency, duty });

impl Crosses<'_> for Pulse {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.length() << 1 | u32::from(self.level() == Level::High));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let both = from.take::<u32>()?;
        Ok(Self::new(if both & 1 == 0 { Level::Low } else { Level::High }, both >> 1))
    }
}

/// How the answer to all that is asked of the hardware starts. What it has besides is behind an `Ok`.
pub fn put_answer(to: &mut Writer<'_>, answer: Result<(), Refusal>) {
    to.put(answer.err());
}

pub fn read_answer(from: &mut Reader<'_>) -> Result<Result<(), Refusal>, Bad> {
    Ok(from.take::<Option<Refusal>>()?.map_or(Ok(()), Err))
}

/// The end of a message, as it came. It is only read by whoever wants to know, so what can be in there takes no room in an
/// app that never uses it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rest<'a>(&'a [u8]);

impl<'a> Rest<'a> {
    /// Whoever writes the message puts it right after this.
    pub const FOLLOWS: Self = Self(&[]);

    /// To take one thing after the other. Whoever does says at the end that there is no more.
    pub const fn reader(self) -> Reader<'a> {
        Reader::new(self.0)
    }

    pub fn open<T: Crosses<'a>>(self) -> Result<T, Bad> {
        let mut from = self.reader();
        let value = from.take()?;
        from.finish()?;
        Ok(value)
    }
}

impl<'a> Crosses<'a> for Rest<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.raw(self.0);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        from.raw(from.rest().len()).map(Self)
    }
}

/// How many bytes of a row cross at once. What is longer goes in pieces.
pub const ROW: usize = 512;

/// Something that always takes the same number of bytes, so that many of them can be counted without looking at each.
pub trait Item: Copy + for<'a> Crosses<'a> {
    const SIZE: usize;
    /// How many of them are in one row at most.
    const MOST: usize = ROW / Self::SIZE;
}

impl Item for u16 {
    const SIZE: usize = 2;
}

impl Item for u32 {
    const SIZE: usize = 4;
}

impl Item for Pulse {
    const SIZE: usize = 4;
}

/// Many of the same, up to [`Item::MOST`]. Who writes it has them as they are, and who reads it takes them out of the bytes
/// one by one.
#[derive(Clone, Copy)]
pub struct Row<'a, T>(Values<'a, T>);

#[derive(Clone, Copy)]
enum Values<'a, T> {
    Here(&'a [T]),
    /// Each of them was looked at.
    Crossed(&'a [u8]),
}

impl<'a, T: Item> Row<'a, T> {
    /// None is that there are more than one row has.
    pub fn new(values: &'a [T]) -> Option<Self> {
        (values.len() <= T::MOST).then_some(Self(Values::Here(values)))
    }

    pub fn len(&self) -> usize {
        match self.0 {
            Values::Here(values) => values.len(),
            Values::Crossed(bytes) => bytes.len() / T::SIZE,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn values(self) -> impl Iterator<Item = T> {
        let value = move |at: usize| match self.0 {
            Values::Here(values) => values.get(at).copied(),
            Values::Crossed(bytes) => Reader::new(bytes.get(at * T::SIZE..)?).take().ok(),
        };
        (0..self.len()).map_while(value)
    }

    /// Gives as many as there is room for.
    pub fn copy_to(self, into: &mut [T]) -> &[T] {
        let count = into.iter_mut().zip(self.values()).map(|(place, value)| *place = value).count();
        &into[..count]
    }
}

impl<'a, T: Item> Crosses<'a> for Row<'a, T> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.len() as u16);
        self.values().for_each(|value| value.write(to));
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let count = usize::from(from.take::<u16>()?);
        if count > T::MOST {
            return Err(Bad);
        }
        let bytes = from.raw(count * T::SIZE)?;
        let row = Self(Values::Crossed(bytes));
        if row.values().count() == count { Ok(row) } else { Err(Bad) }
    }
}

impl<T: Item + PartialEq> PartialEq for Row<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        self.values().eq(other.values())
    }
}

impl<T: Item + Eq> Eq for Row<'_, T> {}

impl<T: Item + fmt::Debug> fmt::Debug for Row<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.values()).finish()
    }
}

/// The same for whoever asks with them.
pub(crate) fn row<T: Item>(values: &[T]) -> Result<Row<'_, T>, Refusal> {
    Row::new(values).ok_or(Refusal::NotPossible)
}

/// Goes through something long a piece at a time, and says with each whether more come. Nothing at all is one empty piece.
pub(crate) fn pieces<T>(all: &[T], most: usize) -> impl Iterator<Item = (&[T], bool)> {
    let count = all.len().div_ceil(most).max(1);
    (0..count).map(move |at| {
        let rest = &all[at * most..];
        (&rest[..rest.len().min(most)], at + 1 < count)
    })
}
