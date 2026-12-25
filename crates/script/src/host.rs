// SPDX-License-Identifier: GPL-3.0-only

//! What a script sees of the device, and how the two exchange values.

use core::marker::PhantomData;

use crate::fault::Fault;
use crate::object::{self, Names};
use crate::script::Script;
use crate::value::{Kind, Value};

/// Who runs scripts: the functions that it gives them, and how those fail.
pub trait Host: 'static {
    /// A function that scripts can call. The host answers each one when it is ready.
    type Function: Copy + 'static;
    /// A module, or a kind of object that a module makes.
    type Class: Copy + PartialEq + 'static;
    /// Why a function of the host stops a script.
    type Fault: Copy;

    /// The first one has the names that a script finds without a module, such as `print`.
    const CLASSES: &'static [Class<Self::Class, Self::Function>];
}

/// The members of a module or of an object. They are part of the program, so a script pays no memory for them.
pub struct Class<C: 'static, F: 'static> {
    pub name: C,
    pub members: &'static [(&'static str, Member<F>)],
    /// The function that hears of an object of this class that no script reaches any more.
    pub dropped: Option<F>,
}

#[derive(Clone, Copy)]
pub enum Member<F> {
    Function(F),
    Number(f64),
    Text(&'static str),
}

pub(crate) struct Table<H>(PhantomData<fn() -> H>);

impl<H: Host> Table<H> {
    pub const NAMES: &'static dyn Names = &Self(PhantomData);
}

impl<H: Host> Names for Table<H> {
    fn find(&self, class: u8, name: &[u8]) -> Option<(u8, object::Member)> {
        let members = H::CLASSES.get(class as usize)?.members;
        let place = members.iter().position(|member| member.0.as_bytes() == name)?;
        let member = match members.get(place)?.1 {
            Member::Function(_) => object::Member::Function,
            Member::Number(number) => object::Member::Number(number),
            Member::Text(text) => object::Member::Text(text),
        };
        Some((place as u8, member))
    }
}

/// A Rust type that an argument, a field or an element is read as.
pub trait Argument: Sized {
    const KIND: Kind;

    /// Nothing when the value is of another kind, or out of range.
    fn read<H: Host>(script: &Script<H>, value: Value) -> Option<Self>;

    /// What it is when the script left it out, if it may.
    fn missing() -> Option<Self> {
        None
    }

    /// Whether [`Self::KIND`] is what was missing.
    fn fits(kind: Kind) -> bool {
        kind == Self::KIND
    }
}

/// What the script may leave out.
impl<T: Argument> Argument for Option<T> {
    const KIND: Kind = T::KIND;

    fn read<H: Host>(script: &Script<H>, value: Value) -> Option<Self> {
        T::read(script, value).map(Some)
    }

    fn missing() -> Option<Self> {
        Some(None)
    }

    fn fits(kind: Kind) -> bool {
        T::fits(kind)
    }
}

impl Argument for f64 {
    const KIND: Kind = Kind::Number;

    fn read<H: Host>(script: &Script<H>, value: Value) -> Option<Self> {
        script.number(value)
    }
}

impl Argument for i32 {
    const KIND: Kind = Kind::Number;

    /// Cuts a fraction off.
    fn read<H: Host>(script: &Script<H>, value: Value) -> Option<Self> {
        let number = script.number(value)?;
        i32::try_from(number as i64).ok().filter(|_| !number.is_nan())
    }
}

impl Argument for u32 {
    const KIND: Kind = Kind::Number;

    /// Cuts a fraction off.
    fn read<H: Host>(script: &Script<H>, value: Value) -> Option<Self> {
        let number = script.number(value)?;
        u32::try_from(number as i64).ok().filter(|_| !number.is_nan())
    }
}

impl Argument for bool {
    const KIND: Kind = Kind::Boolean;

    fn read<H: Host>(_: &Script<H>, value: Value) -> Option<Self> {
        match value {
            Value::TRUE => Some(true),
            Value::FALSE => Some(false),
            _ => None,
        }
    }
}

/// Any value but `undefined` and `null`.
impl Argument for Value {
    const KIND: Kind = Kind::Object;

    fn read<H: Host>(_: &Script<H>, value: Value) -> Option<Self> {
        Some(value)
    }
}

macro_rules! handles {
    ($($(#[$note:meta])* $name:ident = $kind:ident $(| $other:ident)*;)*) => {$(
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct $name(pub(crate) Value);

        impl Argument for $name {
            const KIND: Kind = Kind::$kind;

            fn read<H: Host>(script: &Script<H>, value: Value) -> Option<Self> {
                Self::fits(script.kind(value)).then_some(Self(value))
            }

            fn fits(kind: Kind) -> bool {
                matches!(kind, Kind::$kind $(| Kind::$other)*)
            }
        }

        impl From<$name> for Value {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    )*};
}

handles! {
    /// A text, for [`Script::text`].
    Text = Text;
    /// An `ArrayBuffer` or a typed array, for [`Script::bytes`].
    Bytes = Buffer | View;
    /// An array, for [`Script::length`] and [`Script::element`].
    List = Array;
    /// An object, for [`Script::field`] and [`Script::set`].
    Object = Object;
    /// A function, for [`Script::call`]. It may be one of the host's own.
    Function = Function | Foreign;
}

/// The texts that stand for the values of a type, such as `"8n1"` for how a serial port speaks.
pub trait Choice: Copy + 'static {
    const CHOICES: &'static [(&'static str, Self)];
}

/// One of the texts of a [`Choice`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OneOf<C>(pub C);

impl<C: Choice> Argument for OneOf<C> {
    const KIND: Kind = Kind::Text;

    fn read<H: Host>(script: &Script<H>, value: Value) -> Option<Self> {
        let text = script.text(Text::read(script, value)?);
        C::CHOICES.iter().find(|choice| choice.0.as_bytes() == text).map(|choice| Self(choice.1))
    }
}

/// Where the host found a value.
#[derive(Clone, Copy)]
pub(crate) enum Site {
    Argument(u8),
    Field,
}

impl Site {
    /// Reads the value, or says what is wrong with it.
    pub fn read<T: Argument, H: Host>(self, script: &Script<H>, value: Value) -> Result<T, Fault> {
        if value.is_nothing() {
            return T::missing().ok_or(match self {
                Self::Argument(index) => Fault::MissingArgument(index),
                Self::Field => Fault::MissingField,
            });
        }
        T::read(script, value).ok_or_else(|| {
            let (wanted, given) = (T::KIND, script.kind(value));
            match self {
                Self::Argument(index) if T::fits(given) => Fault::BadArgument(index),
                Self::Argument(index) => Fault::WrongArgument { index, wanted, given },
                Self::Field if T::fits(given) => Fault::BadField,
                Self::Field => Fault::WrongField { wanted, given },
            }
        })
    }
}
