// SPDX-License-Identifier: GPL-3.0-only

/// One of a few things that a key of the remote goes through. The number beside each is how a code has it.
macro_rules! choice {
    ($(#[$about:meta])* $name:ident { $($(#[$note:meta])* $value:ident = $code:literal,)+ }) => {
        $(#[$about])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $name {
            $($(#[$note])* $value = $code,)+
        }

        impl $name {
            /// In the order in which the remote goes through them.
            pub const ALL: &'static [Self] = &[$(Self::$value),+];

            /// The one after this. After the last comes the first.
            pub fn next(self) -> Self {
                Self::numbered(self.number() + 1).unwrap_or(Self::ALL[0])
            }

            /// A file has its place in the order.
            pub(crate) fn number(self) -> u32 {
                Self::ALL.iter().take_while(|other| **other != self).count() as u32
            }

            pub(crate) fn numbered(number: u32) -> Option<Self> {
                Self::ALL.get(number as usize).copied()
            }
        }
    };
}

pub(crate) use choice;
