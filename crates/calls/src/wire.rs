// SPDX-License-Identifier: GPL-3.0-only

/// These bytes are no message. Whoever wrote them did not follow the rules here, by mistake or not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bad;

/// Puts values one after the other. When there is no room for one, nothing after it is written either.
pub struct Writer<'a> {
    into: &'a mut [u8],
    at: usize,
    is_over: bool,
}

/// Takes them out again. Nothing in the bytes is believed before it was compared with what is there.
#[derive(Clone)]
pub struct Reader<'a> {
    left: &'a [u8],
}

/// Something that has a form of its own among the bytes. Numbers are little-endian, and a text has its length first.
pub trait Crosses<'a>: Sized {
    fn write(&self, to: &mut Writer<'_>);
    fn read(from: &mut Reader<'a>) -> Result<Self, Bad>;
}

impl<'a> Writer<'a> {
    pub const fn new(into: &'a mut [u8]) -> Self {
        Self { into, at: 0, is_over: false }
    }

    pub fn raw(&mut self, bytes: &[u8]) {
        match self.into.get_mut(self.at..self.at + bytes.len()) {
            Some(place) if !self.is_over => {
                place.copy_from_slice(bytes);
                self.at += bytes.len();
            }
            _ => self.refuse(),
        }
    }

    /// What is written here cannot cross.
    pub const fn refuse(&mut self) {
        self.is_over = true;
    }

    /// All that is left, for whoever fills it, who says how much it took.
    pub fn fill(&mut self, fill: impl FnOnce(&mut [u8]) -> usize) {
        if !self.is_over {
            let rest = &mut self.into[self.at..];
            let room = rest.len();
            self.at += fill(rest).min(room);
        }
    }

    /// Goes back to here when `write` does not fit, as if it was never tried.
    pub fn try_to(&mut self, write: impl FnOnce(&mut Self)) -> bool {
        let before = (self.at, self.is_over);
        write(self);
        let has_fit = !self.is_over;
        if !has_fit {
            (self.at, self.is_over) = before;
        }
        has_fit
    }

    /// Changes a byte that was written before.
    pub fn change(&mut self, at: usize, byte: u8) {
        if let Some(place) = self.into[..self.at].get_mut(at) {
            *place = byte;
        }
    }

    /// How much was written until now.
    pub const fn length(&self) -> usize {
        self.at
    }

    /// How long all of it is, or none when something did not fit.
    pub const fn finish(self) -> Option<usize> {
        if self.is_over { None } else { Some(self.at) }
    }
}

impl<'a> Reader<'a> {
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { left: bytes }
    }

    pub fn raw(&mut self, count: usize) -> Result<&'a [u8], Bad> {
        let (taken, left) = self.left.split_at_checked(count).ok_or(Bad)?;
        self.left = left;
        Ok(taken)
    }

    /// All that was not read.
    pub const fn rest(&self) -> &'a [u8] {
        self.left
    }

    /// There may be nothing left.
    pub const fn finish(self) -> Result<(), Bad> {
        if self.left.is_empty() { Ok(()) } else { Err(Bad) }
    }

    pub fn take<T: Crosses<'a>>(&mut self) -> Result<T, Bad> {
        T::read(self)
    }

    /// As many of them as it says there are. `all` is where they go, and more than it has room for is not a message.
    pub(crate) fn many<'t, T: Crosses<'a>>(&mut self, all: &'t mut [T]) -> Result<&'t [T], Bad> {
        let count = usize::from(self.take::<u8>()?);
        let all = all.get_mut(..count).ok_or(Bad)?;
        for place in &mut *all {
            *place = self.take()?;
        }
        Ok(all)
    }
}

impl Writer<'_> {
    pub fn put<'v, T: Crosses<'v>>(&mut self, value: T) {
        value.write(self);
    }

    /// `most` is what the other side has room for, which is never more than 255.
    pub(crate) fn many<'v, T: Crosses<'v>>(&mut self, all: &[T], most: usize) {
        let (Ok(count), true) = (u8::try_from(all.len()), all.len() <= most) else { return self.refuse() };
        self.put(count);
        all.iter().for_each(|value| value.write(self));
    }
}

/// The one way for all numbers, so that each message does not have a copy of it for each of its numbers.
impl Reader<'_> {
    #[inline(never)]
    fn number(&mut self, size: usize) -> Result<u32, Bad> {
        Ok(self.raw(size)?.iter().rev().fold(0, |number, byte| number << 8 | u32::from(*byte)))
    }
}

impl Writer<'_> {
    #[inline(never)]
    fn number(&mut self, number: u32, size: usize) {
        self.raw(&number.to_le_bytes()[..size]);
    }
}

macro_rules! numbers {
    ($($type:ty)+) => {$(
        impl Crosses<'_> for $type {
            fn write(&self, to: &mut Writer<'_>) {
                to.number(*self as u32, size_of::<Self>());
            }

            fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
                Ok(from.number(size_of::<Self>())? as Self)
            }
        }
    )+};
}

numbers!(u8 u16 u32 i16 i32);

impl Crosses<'_> for u64 {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(*self as u32);
        to.put((*self >> 32) as u32);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let (low, high) = (from.take::<u32>()?, from.take::<u32>()?);
        Ok(Self::from(high) << 32 | Self::from(low))
    }
}

impl Crosses<'_> for bool {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(u8::from(*self));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        match from.take::<u8>()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Bad),
        }
    }
}

impl<'a> Crosses<'a> for &'a [u8] {
    fn write(&self, to: &mut Writer<'_>) {
        let Ok(length) = u16::try_from(self.len()) else { return to.refuse() };
        to.put(length);
        to.raw(self);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let length = from.take::<u16>()?;
        from.raw(length.into())
    }
}

impl<'a> Crosses<'a> for &'a str {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.as_bytes());
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        str::from_utf8(from.take()?).map_err(|_| Bad)
    }
}

/// There are always so many, so nothing says how many.
impl<'a, T: Crosses<'a> + Copy + Default, const COUNT: usize> Crosses<'a> for [T; COUNT] {
    fn write(&self, to: &mut Writer<'_>) {
        self.iter().for_each(|value| value.write(to));
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut all = [T::default(); COUNT];
        for place in &mut all {
            *place = from.take()?;
        }
        Ok(all)
    }
}

impl<'a, T: Crosses<'a>> Crosses<'a> for Option<T> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.is_some());
        if let Some(value) = self {
            value.write(to);
        }
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        from.take::<bool>()?.then(|| from.take()).transpose()
    }
}

/// A struct whose parts cross one after the other.
macro_rules! crosses_whole {
    ($type:ident $(<$life:lifetime>)? { $($part:ident),+ $(,)? }) => {
        impl<'a> $crate::wire::Crosses<'a> for $type $(<$life>)? {
            fn write(&self, to: &mut $crate::wire::Writer<'_>) {
                $($crate::wire::Crosses::write(&self.$part, to);)+
            }

            fn read(from: &mut $crate::wire::Reader<'a>) -> Result<Self, $crate::wire::Bad> {
                Ok(Self { $($part: from.take()?),+ })
            }
        }
    };
}

/// An enum: the number of the case, and then what it has. A number stays with its case for good.
macro_rules! crosses_as {
    ($type:ident $(<$life:lifetime>)? {
        $($number:literal => $case:ident $(($($part:ident),+))? $({ $($name:ident),+ })?),+ $(,)?
    }) => {
        impl<'a> $crate::wire::Crosses<'a> for $type $(<$life>)? {
            fn write(&self, to: &mut $crate::wire::Writer<'_>) {
                match self {
                    $(Self::$case $(($($part),+))? $({ $($name),+ })? => {
                        to.put::<u8>($number);
                        $($($crate::wire::Crosses::write($part, to);)+)?
                        $($($crate::wire::Crosses::write($name, to);)+)?
                    })+
                }
            }

            fn read(from: &mut $crate::wire::Reader<'a>) -> Result<Self, $crate::wire::Bad> {
                Ok(match from.take::<u8>()? {
                    $($number => {
                        $($(let $part = from.take()?;)+)?
                        $($(let $name = from.take()?;)+)?
                        Self::$case $(($($part),+))? $({ $($name),+ })?
                    })+
                    _ => return Err($crate::wire::Bad),
                })
            }
        }
    };
}

pub(crate) use {crosses_as, crosses_whole};
