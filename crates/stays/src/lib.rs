// SPDX-License-Identifier: GPL-3.0-only

//! What can stay in memory while the code that made it goes.
//!
//! The code of an area is loaded from the card in parts, and a part goes when another one needs its memory. Its fixed
//! words, its tables and its functions go with it, and a reference to one of them would then lead to something else. To
//! the compiler such a reference is as good as any other, because it knows nothing of code that goes.
//!
//! So whatever is kept beyond a call into a part is [`Stays`], which no reference and no function is.

#![no_std]
#![forbid(unsafe_code)]

use core::{
    alloc::Layout,
    cell::Cell,
    convert::Infallible,
    num::{NonZeroI16, NonZeroU8, NonZeroU16, NonZeroU32},
    ops::{Range, RangeInclusive},
};

/// Makes a type [`Stays`], when all of its fields are. It uses the trait by its own name, so import it with a `use`. A
/// macro, which cannot, says where the trait is: `#[stays($crate::Stays)]`.
///
/// ```
/// use oxiflipper_stays::Stays;
///
/// #[derive(Stays)]
/// enum Screen {
///     Page { row: usize },
///     Failed(Why),
/// }
///
/// #[derive(Stays)]
/// enum Why {
///     Full,
/// }
/// ```
///
/// Words of a part do not stay. Keep which one it is, as above, or the letters:
///
/// ```compile_fail,E0277
/// use oxiflipper_stays::Stays;
///
/// #[derive(Stays)]
/// struct Failed {
///     why: &'static str,
/// }
/// ```
///
/// Neither does a function:
///
/// ```compile_fail,E0277
/// use oxiflipper_stays::Stays;
///
/// #[derive(Stays)]
/// struct Then(fn(u32) -> u32);
/// ```
pub use oxiflipper_stays_derive::Stays;

/// It leads to nothing outside of itself, and there is nothing to do when it goes. So it means the same after the code
/// that made it is gone, also when its bytes were somewhere else meanwhile.
///
/// It is only written with the derive, which looks at each field. An `impl` by hand says that somebody looked.
pub trait Stays: 'static {}

macro_rules! stay {
    ($($Type:ty),*) => {
        $(impl Stays for $Type {})*
    };
}

stay!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64, bool, char, ());
stay!(NonZeroI16, NonZeroU8, NonZeroU16, NonZeroU32, Infallible, Layout);

impl<T: Stays, const LENGTH: usize> Stays for [T; LENGTH] {}
impl<T: Stays> Stays for Cell<T> {}
impl<T: Stays> Stays for Option<T> {}
impl<T: Stays, E: Stays> Stays for Result<T, E> {}
impl<T: Stays> Stays for Range<T> {}
impl<T: Stays> Stays for RangeInclusive<T> {}
impl<A: Stays, B: Stays> Stays for (A, B) {}
impl<A: Stays, B: Stays, C: Stays> Stays for (A, B, C) {}
impl<A: Stays, B: Stays, C: Stays, D: Stays> Stays for (A, B, C, D) {}
