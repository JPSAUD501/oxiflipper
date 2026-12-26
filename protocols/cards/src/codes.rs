// SPDX-License-Identifier: GPL-3.0-only

/// What the codes of a field mean. The codes that nobody knows stay as they are.
macro_rules! codes {
    ($(#[$about:meta])* $name:ident: $number:ty { $($(#[$note:meta])* $kind:ident = $code:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $name {
            $($(#[$note])* $kind,)*
            Other($number),
        }

        impl $name {
            pub const fn of(code: $number) -> Self {
                match code {
                    $($code => Self::$kind,)*
                    _ => Self::Other(code),
                }
            }
        }
    };
}
