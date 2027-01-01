// SPDX-License-Identifier: GPL-3.0-only

//! The doors of the areas, with a chip behind them that answers with whatever is there. Each has the calls of its trait as
//! they are written there.

use core::{hint::black_box, mem::MaybeUninit};


pub fn anything<T>() -> T {
    // SAFETY: this program is only measured, so nobody reads it.
    unsafe { black_box(MaybeUninit::uninit()).assume_init() }
}

macro_rules! calls {
    () => {};
    (async fn $name:ident(&$($self:ident)+ $(, $given:ident: $type:ty)*) $(-> $answer:ty)?; $($rest:tt)*) => {
        async fn $name(&$($self)+ $(, $given: $type)*) $(-> $answer)? {
            core::hint::black_box(($($given,)*));
            $crate::doors::anything()
        }
        calls! { $($rest)* }
    };
    (fn $name:ident(&$($self:ident)+ $(, $given:ident: $type:ty)*) $(-> $answer:ty)?; $($rest:tt)*) => {
        fn $name(&$($self)+ $(, $given: $type)*) $(-> $answer)? {
            core::hint::black_box(($($given,)*));
            $crate::doors::anything()
        }
        calls! { $($rest)* }
    };
}

