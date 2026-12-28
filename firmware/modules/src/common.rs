// SPDX-License-Identifier: GPL-3.0-only

//! What is in the firmware in any case, and that each part would have once more: what the compiler calls to copy memory, to
//! fill it and to divide, which is 4 kB, and the end of a panic.

#![allow(unsafe_code)]

use core::{cell::Cell, ffi::c_void, panic::Location};

pub type Panicked = fn(Option<&Location<'_>>) -> !;

type Copy = unsafe extern "C" fn(*mut c_void, *const c_void, usize);
type Fill = unsafe extern "C" fn(*mut c_void, usize, u32);
type Compare = unsafe extern "C" fn(*const c_void, *const c_void, usize) -> i32;

/// What the firmware does for every part.
#[cfg_attr(not(feature = "code"), expect(dead_code, reason = "only a part calls them from here"))]
pub struct Common {
    panicked: Panicked,
    copy: Copy,
    copy_words: Copy,
    slide: Copy,
    fill: Fill,
    fill_words: Fill,
    compare: Compare,
    /// What these two are given and what they give are in registers that no function of Rust has.
    divide: unsafe extern "C" fn(),
    divide_signed: unsafe extern "C" fn(),
}

#[cfg(not(feature = "code"))]
impl Common {
    pub const fn new(panicked: Panicked) -> Self {
        // The names are those of "Run-time ABI for the Arm Architecture", 4.2 and 4.3.4.
        unsafe extern "C" {
            fn __aeabi_memcpy(to: *mut c_void, from: *const c_void, count: usize);
            fn __aeabi_memcpy4(to: *mut c_void, from: *const c_void, count: usize);
            fn __aeabi_memmove(to: *mut c_void, from: *const c_void, count: usize);
            fn __aeabi_memset(to: *mut c_void, count: usize, with: u32);
            fn __aeabi_memset4(to: *mut c_void, count: usize, with: u32);
            fn memcmp(one: *const c_void, other: *const c_void, count: usize) -> i32;
            fn __aeabi_uldivmod();
            fn __aeabi_ldivmod();
        }
        Self {
            panicked,
            copy: __aeabi_memcpy,
            copy_words: __aeabi_memcpy4,
            slide: __aeabi_memmove,
            fill: __aeabi_memset,
            fill_words: __aeabi_memset4,
            compare: memcmp,
            divide: __aeabi_uldivmod,
            divide_signed: __aeabi_ldivmod,
        }
    }
}

/// Where a part finds that. The firmware writes it before any code of the part runs.
#[repr(transparent)]
pub(crate) struct Given(Cell<Option<&'static Common>>);

pub(crate) static GIVEN: Given = Given(Cell::new(None));

// SAFETY: all our tasks run in one interrupt, and a part is only used from there.
unsafe impl Sync for Given {}

impl Given {
    pub(crate) fn set(&self, common: &'static Common) {
        self.0.set(Some(common));
    }
}

#[cfg(feature = "code")]
mod code {
    use core::{arch::naked_asm, ffi::c_void, hint, mem::offset_of, panic::PanicInfo};

    use super::{Common, GIVEN};

    /// The firmware gets no message, so that no part has the code that would put one together.
    #[panic_handler]
    fn panic(info: &PanicInfo<'_>) -> ! {
        match GIVEN.0.get() {
            Some(common) => (common.panicked)(info.location()),
            None => loop {
                hint::spin_loop();
            },
        }
    }

    fn common() -> &'static Common {
        // SAFETY: only code of the part comes here, and the firmware writes it before any of that runs.
        unsafe { GIVEN.0.get().unwrap_unchecked() }
    }

    // These take the place of the ones that come with the compiler, which are weak for that.
    macro_rules! common {
        ($($name:ident($($argument:ident: $Type:ty),*) $(-> $Result:ty)? = $field:ident($($given:expr),*);)*) => {
            $(
                #[unsafe(no_mangle)]
                unsafe extern "C" fn $name($($argument: $Type),*) $(-> $Result)? {
                    // SAFETY: whoever calls it promises the same as for the one in the firmware.
                    unsafe { (common().$field)($($given),*) }
                }
            )*
        };
    }

    common! {
        __aeabi_memcpy(to: *mut c_void, from: *const c_void, count: usize) = copy(to, from, count);
        __aeabi_memcpy4(to: *mut c_void, from: *const c_void, count: usize) = copy_words(to, from, count);
        __aeabi_memcpy8(to: *mut c_void, from: *const c_void, count: usize) = copy_words(to, from, count);
        __aeabi_memmove(to: *mut c_void, from: *const c_void, count: usize) = slide(to, from, count);
        __aeabi_memmove4(to: *mut c_void, from: *const c_void, count: usize) = slide(to, from, count);
        __aeabi_memmove8(to: *mut c_void, from: *const c_void, count: usize) = slide(to, from, count);
        __aeabi_memset(to: *mut c_void, count: usize, with: u32) = fill(to, count, with);
        __aeabi_memset4(to: *mut c_void, count: usize, with: u32) = fill_words(to, count, with);
        __aeabi_memset8(to: *mut c_void, count: usize, with: u32) = fill_words(to, count, with);
        __aeabi_memclr(to: *mut c_void, count: usize) = fill(to, count, 0);
        __aeabi_memclr4(to: *mut c_void, count: usize) = fill_words(to, count, 0);
        __aeabi_memclr8(to: *mut c_void, count: usize) = fill_words(to, count, 0);
        memcmp(one: *const c_void, other: *const c_void, count: usize) -> i32 = compare(one, other, count);
    }

    macro_rules! divisions {
        ($($name:ident = $field:ident;)*) => {
            $(
                #[unsafe(no_mangle)]
                #[unsafe(naked)]
                unsafe extern "C" fn $name() {
                    // The caller has something in all the others. This one is there for a way like this.
                    naked_asm!(
                        "ldr.w r12, 1f",
                        "ldr.w r12, [r12]",
                        "ldr.w r12, [r12, {divide}]",
                        "bx r12",
                        ".p2align 2",
                        "1: .word {given}",
                        divide = const offset_of!(Common, $field),
                        given = sym GIVEN,
                    )
                }
            )*
        };
    }

    divisions! {
        __aeabi_uldivmod = divide;
        __aeabi_ldivmod = divide_signed;
    }
}
