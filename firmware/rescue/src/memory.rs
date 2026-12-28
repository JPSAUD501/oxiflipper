// SPDX-License-Identifier: GPL-3.0-only

//! Copying and clearing memory, as the compiler asks for it by these names (*Run-time ABI for the Arm Architecture*, 4.3.4).
//! The library of the compiler does it faster with 3 KB of unrolled code, which neither program here has room for. These
//! wait for the card or for the flash, and not for this.
//!
//! The words may lie anywhere, which this processor allows for a single one. It is not Rust, because the compiler makes a
//! call to the function itself out of a loop that copies.

use core::arch::global_asm;

global_asm!(
    ".macro oxi_function name",
    ".global \\name",
    ".type \\name, %function",
    ".thumb_func",
    "\\name:",
    ".endm",
    ".section .text.oxi_copy, \"ax\", %progbits",
    ".balign 4",
    // To r0, from r1, r2 bytes. The two may lie over each other.
    "oxi_function __aeabi_memmove",
    "oxi_function __aeabi_memmove4",
    "oxi_function __aeabi_memmove8",
    "subs r3, r0, r1",
    "cmp r3, r2",
    // Forward does no harm, unless the new place begins in the middle of the old one.
    "bhs 1f",
    "add r0, r2",
    "add r1, r2",
    "3: subs r2, #4",
    "blo 4f",
    "ldr r3, [r1, #-4]!",
    "str r3, [r0, #-4]!",
    "b 3b",
    "4: adds r2, #4",
    "beq 6f",
    "5: ldrb r3, [r1, #-1]!",
    "strb r3, [r0, #-1]!",
    "subs r2, #1",
    "bne 5b",
    "6: bx lr",
    "oxi_function __aeabi_memcpy",
    "oxi_function __aeabi_memcpy4",
    "oxi_function __aeabi_memcpy8",
    "1: subs r2, #4",
    "blo 7f",
    "ldr r3, [r1], #4",
    "str r3, [r0], #4",
    "b 1b",
    "7: adds r2, #4",
    "beq 6b",
    "8: ldrb r3, [r1], #1",
    "strb r3, [r0], #1",
    "subs r2, #1",
    "bne 8b",
    "bx lr",
    ".section .text.oxi_fill, \"ax\", %progbits",
    ".balign 4",
    // At r0, r1 bytes, each the lowest one of r2.
    "oxi_function __aeabi_memclr",
    "oxi_function __aeabi_memclr4",
    "oxi_function __aeabi_memclr8",
    "movs r2, #0",
    "oxi_function __aeabi_memset",
    "oxi_function __aeabi_memset4",
    "oxi_function __aeabi_memset8",
    "uxtb r2, r2",
    "orr r2, r2, r2, lsl #8",
    "orr r2, r2, r2, lsl #16",
    "1: subs r1, #4",
    "blo 2f",
    "str r2, [r0], #4",
    "b 1b",
    "2: adds r1, #4",
    "beq 4f",
    "3: strb r2, [r0], #1",
    "subs r1, #1",
    "bne 3b",
    "4: bx lr",
    ".purgem oxi_function",
    ".text",
);
