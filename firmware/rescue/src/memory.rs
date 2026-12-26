// SPDX-License-Identifier: GPL-3.0-only

//! To move bytes over themselves, in little room. The one that comes with the compiler has 1.4 KB, for a speed that
//! nobody needs here: it moves the end of a line, or a few numbers.

/// Whoever knows more about where the bytes are calls it by the other names, which are for the same.
macro_rules! moves {
    ($($name:ident)*) => {$(
        /// # Safety
        ///
        /// Both places have so many bytes that are ours. They may share some.
        #[unsafe(no_mangle)]
        pub unsafe extern "aapcs" fn $name(to: *mut u8, from: *const u8, count: usize) {
            // SAFETY: the caller has just promised it.
            unsafe { shift(to, from, count) }
        }
    )*};
}

moves!(__aeabi_memmove __aeabi_memmove4 __aeabi_memmove8);

/// # Safety
///
/// As that of whoever calls it.
#[inline(never)]
unsafe fn shift(to: *mut u8, from: *const u8, count: usize) {
    let is_up = to.addr() > from.addr();
    for step in 0..count {
        let at = if is_up { count - 1 - step } else { step };
        // SAFETY: it is one of `count`. The compiler would take a plain loop for a move, and call this again.
        unsafe { to.add(at).write_volatile(from.add(at).read_volatile()) };
    }
}
