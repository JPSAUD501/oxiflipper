// SPDX-License-Identifier: GPL-3.0-only

//! The tables of what a script finds: a class for each kind of thing, with its functions first and then what else is there.
//! So the place of a function is the same in its class, which the engine reads, and in the table of what it does.

/// Makes `Thing` with a name for each class, `CLASSES` for the engine, and `find` for what a function of them does. The
/// first line has the type of that, and the number of the first class.
macro_rules! things {
    ($does:ty, $first:expr;
    $(
        $(#[$note:meta])*
        $thing:ident $($owned:literal)? { $($name:literal: $call:expr,)* $(; $($other:literal = $member:expr,)*)? }
    )*) => {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum Thing {
            $($(#[$note])* $thing,)*
        }

        impl Thing {
            pub const fn id(self) -> oxiflipper_script::ClassId {
                $first.plus(self as u8)
            }
        }

        /// All of them, in one table for the engine.
        pub const CLASSES: &[oxiflipper_script::Class] = &[$(oxiflipper_script::Class {
            name: stringify!($thing),
            members: &[
                $(($name, oxiflipper_script::Member::Function),)*
                $($(($other, $member),)*)?
            ],
            is_owned: false $(|| $owned)?,
        }),*];

        /// What the function at this place of a class does.
        fn find(class: u8, item: u8) -> Option<$does> {
            static CALLS: &[&[$does]] = &[$(&[$($call),*]),*];
            CALLS.get(usize::from(class))?.get(usize::from(item)).copied()
        }
    };
}

pub(super) use things;
