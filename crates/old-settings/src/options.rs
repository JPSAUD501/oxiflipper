// SPDX-License-Identifier: GPL-3.0-only

//! What the options of the files of text have in common: each has one line, with its name and its value.

use oxiflipper_design::Text;
use oxiflipper_files::{Data, Fault, List, Value};

/// The options of one file, in the order that Momentum writes them.
pub(crate) trait Options {
    fn names(&self) -> &'static [&'static str];
    fn option(&self, at: usize) -> Option<&dyn Kept>;
    fn option_mut(&mut self, at: usize) -> Option<&mut dyn Kept>;
}

/// The value of an option.
pub(crate) trait Kept {
    /// Takes what a line says. With a fault, it is what Momentum makes of the line, or as it was when that is nothing.
    fn take(&mut self, value: Value<'_>) -> Result<(), Fault>;
    fn data(&self) -> Data<'_>;
}

/// A struct that is a file: each option with its name there, its type and what it is on a new device.
macro_rules! options {
    (
        $(#[$about:meta])*
        pub struct $file:ident {
            $($(#[$what:meta])* $name:literal $option:ident: $type:ty = $first:expr,)+
        }
    ) => {
        $(#[$about])*
        #[derive(Clone, PartialEq, Eq, Debug)]
        pub struct $file {
            $($(#[$what])* pub $option: $type,)+
        }

        impl Default for $file {
            fn default() -> Self {
                Self { $($option: $first,)+ }
            }
        }

        impl $crate::options::Options for $file {
            fn names(&self) -> &'static [&'static str] {
                &[$($name),+]
            }

            fn option(&self, at: usize) -> Option<&dyn $crate::options::Kept> {
                let options: [&dyn $crate::options::Kept; _] = [$(&self.$option),+];
                options.get(at).copied()
            }

            fn option_mut(&mut self, at: usize) -> Option<&mut dyn $crate::options::Kept> {
                let options: [&mut dyn $crate::options::Kept; _] = [$(&mut self.$option),+];
                options.into_iter().nth(at)
            }
        }
    };
}
pub(crate) use options;

/// An enum that the file has as a number, from 0 on.
macro_rules! numbered {
    ($($(#[$about:meta])* pub enum $kind:ident { $($(#[$what:meta])* $one:ident,)+ })+) => {$(
        $(#[$about])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $kind {
            $($(#[$what])* $one,)+
        }

        impl $kind {
            const ALL: &[Self] = &[$(Self::$one),+];
        }

        impl $crate::options::Kept for $kind {
            fn take(&mut self, value: Value<'_>) -> Result<(), Fault> {
                let (number, more) = $crate::options::first(value.numbers::<u32>())?;
                let one = usize::try_from(number).ok().and_then(|at| Self::ALL.get(at));
                // Momentum takes the last one for a number that is too high.
                let Some(one) = one.or(Self::ALL.last()) else { return Err(Fault::OutOfRange) };
                *self = *one;
                if number as usize >= Self::ALL.len() { Err(Fault::OutOfRange) } else { more }
            }

            fn data(&self) -> Data<'_> {
                Data::Number(*self as u32)
            }
        }
    )+};
}
pub(crate) use numbered;

/// The first word, and whether it is alone. Momentum does not look at the others.
pub(crate) fn first<T>(mut words: List<'_, T>) -> Result<(T, Result<(), Fault>), Fault> {
    let word = words.next().ok_or(Fault::TooFew)?.map_err(|error| error.fault)?;
    Ok((word, if words.next().is_some() { Err(Fault::TooMany) } else { Ok(()) }))
}

impl Kept for bool {
    fn take(&mut self, value: Value<'_>) -> Result<(), Fault> {
        let (is_on, more) = first(value.switches())?;
        *self = is_on;
        more
    }

    fn data(&self) -> Data<'_> {
        Data::Switch(*self)
    }
}

/// A number that is at least `LEAST` and at most `MOST`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Number<const LEAST: i32, const MOST: i32>(i32);

impl<const LEAST: i32, const MOST: i32> Number<LEAST, MOST> {
    /// The nearest that there can be.
    pub const fn nearest(number: i32) -> Self {
        Self(if number < LEAST {
            LEAST
        } else if number > MOST {
            MOST
        } else {
            number
        })
    }

    pub const fn get(self) -> i32 {
        self.0
    }
}

impl<const LEAST: i32, const MOST: i32> Kept for Number<LEAST, MOST> {
    fn take(&mut self, value: Value<'_>) -> Result<(), Fault> {
        let (number, more) = first(value.numbers::<i32>())?;
        if LEAST >= 0 && number < 0 {
            // Momentum reads these without a sign, and one that has it is no number there.
            return Err(Fault::OutOfRange);
        }
        *self = Self::nearest(number);
        if self.0 == number { more } else { Err(Fault::OutOfRange) }
    }

    fn data(&self) -> Data<'_> {
        Data::Signed(self.0)
    }
}

impl<const BYTES: usize> Kept for Text<BYTES> {
    fn take(&mut self, value: Value<'_>) -> Result<(), Fault> {
        *self = Self::of(value.beginning());
        let text = value.text().map_err(|error| error.fault)?;
        if self.as_str() == text { Ok(()) } else { Err(Fault::TooLong) }
    }

    fn data(&self) -> Data<'_> {
        Data::Text(self.as_str())
    }
}
