// SPDX-License-Identifier: GPL-3.0-only

//! What the compiler calls by itself: arithmetic that the chip does not have, and copying. The firmware has these in flash
//! for itself, so a module gets them from there, and not in a copy of its own.
//!
//! In a module each of them is one jump, to an address that the loader writes behind it. The file only has the number of
//! the function there, and which number is which is a part of the build that a module names. So one that was made with
//! another list is refused before any of it runs.
//!
//! `lent.` in front of a name tells `cargo modules` that the firmware has it. What the compiler calls and is not in this
//! list is in the module, as any other code.

/// Defines them in a module. What it does not call is not in it, and what no module calls takes nothing in flash.
#[doc(hidden)]
#[macro_export]
macro_rules! borrow_from_the_firmware {
    () => {
        core::arch::global_asm!(
            ".macro lent names:vararg",
            ".irp name, \\names",
            ".section .text.lent.\\name, \"ax\", %progbits",
            ".balign 4",
            ".global \\name",
            ".type \\name, %function",
            ".thumb_func",
            "\\name:",
            "ldr.w pc, [pc]",
            ".weak lent.\\name",
            ".word lent.\\name",
            ".size \\name, 8",
            ".endr",
            ".endm",
            "lent memcpy, memmove, memset, memcmp",
            "lent __aeabi_memcpy, __aeabi_memcpy4, __aeabi_memcpy8",
            "lent __aeabi_memmove, __aeabi_memmove4, __aeabi_memmove8",
            "lent __aeabi_memset, __aeabi_memset4, __aeabi_memset8",
            "lent __aeabi_memclr, __aeabi_memclr4, __aeabi_memclr8",
            "lent __aeabi_dadd, __aeabi_dsub, __aeabi_dmul, __aeabi_ddiv",
            "lent __aeabi_dcmpeq, __aeabi_dcmplt, __aeabi_dcmple, __aeabi_dcmpge, __aeabi_dcmpgt, __aeabi_dcmpun",
            "lent __aeabi_i2d, __aeabi_ui2d, __aeabi_l2d, __aeabi_ul2d, __aeabi_f2d",
            "lent __aeabi_d2iz, __aeabi_d2uiz, __aeabi_d2lz, __aeabi_d2ulz, __aeabi_d2f",
            "lent __aeabi_ldivmod, __aeabi_uldivmod, __aeabi_llsl, __aeabi_llsr, __aeabi_lasr",
            ".purgem lent",
            ".text",
        );
    };
}
