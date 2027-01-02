// SPDX-License-Identifier: GPL-3.0-only

//! Calls of two bytes. A `bl` takes four, and the firmware has tens of thousands. `svc #n` takes two, and the core itself
//! puts R0 to R3, R12, LR, where it goes on and the flags on the stack for it. So [`called`] only has to change two of
//! those words: LR says where the caller goes on, and the core goes on in the function that has this number. That one runs as
//! if `bl` had called it, and returns without a second exception. A number can also be that of a jump, the `b.w` at the end
//! of a function: that one leaves LR as it is.
//!
//! An `svc` has room for 255 of them, and 0 is for `cage.rs`. `udf #n` is an instruction that no chip has, and gives as many
//! more by way of the fault. So do 0xb700 to 0xb8ff, which are none on this core. With the interrupts off an `svc` is a fault
//! too, so [`broke`] knows all of them.
//!
//! No source says any of this: tools/cut makes the calls in the finished program and writes the table. Who calls is the
//! firmware and never an app, whose stack is another one: `cage.rs` looks at that before it asks here. What was only seen in
//! an emulator is in docs/architecture/short-calls.md.

use core::arch::naked_asm;

/// Where the numbers of `udf` begin in the table, and those of what is no instruction.
const UDF: u32 = 256;
const NONE: u32 = 512;

unsafe extern "C" {
    /// One word for each number, which tools/cut writes: where the function is, and in the lowest bit whether it is called. In
    /// a program without short calls it is nowhere.
    static _short_calls: u32;
}

/// For the handler of `svc`, with its registers as the core left them, when R0 has the number and R1 where the caller goes
/// on. It ends the exception.
#[unsafe(naked)]
pub unsafe extern "C" fn called() {
    naked_asm!(
        "movw r2, #:lower16:{table}",
        "movt r2, #:upper16:{table}",
        "ldr r2, [r2, r0, lsl #2]",
        // A jump leaves who called before as it is.
        "lsls r3, r2, #31",
        "itt ne",
        "orrne r1, r1, #1",
        "strne r1, [sp, #20]",
        // The core wants this one without the lowest bit.
        "bic r2, r2, #1",
        "str r2, [sp, #24]",
        "bx lr",
        table = sym _short_calls,
    )
}

/// For the handler of every fault, with its registers as the core left them, when it was the firmware that ran. Anything but
/// a short call goes on to `crash.rs`, which finds all as it was but for R0 to R3 and R12, and those are on the stack.
#[unsafe(naked)]
pub unsafe extern "C" fn broke() {
    unsafe extern "C" {
        fn DefaultHandler();
    }
    naked_asm!(
        "movw r3, #:lower16:{status}",
        "movt r3, #:upper16:{status}",
        "ldrd r2, r0, [r3]",
        // It was forced to be this one, and nothing else.
        "cmp r0, #{forced}",
        "bne 9f",
        "ldr r1, [sp, #24]",
        "cbnz r2, 2f",
        // The only fault without a status is an `svc` that may not come now. The core goes on behind it, as Zephyr's handler
        // counts on too.
        "ldrh r0, [r1, #-2]",
        "sub r0, r0, #{svc}",
        "cmp r0, #255",
        "bhi 9f",
        "cbz r0, 9f",
        "b {called}",
        "2:",
        "cmp r2, #{undefined}",
        "bne 9f",
        "ldrh r0, [r1], #2",
        "sub r0, r0, #{none}",
        "cmp r0, #{nones}",
        "add r0, r0, #{none_at}",
        "blo 3f",
        "sub r0, r0, #{udf} - {none} + {none_at} - {udf_at}",
        "sub r12, r0, #{udf_at} + 1",
        "cmp r12, #{udfs}",
        "bhs 9f",
        "3:",
        // Or the next fault would seem to be this one.
        "str r2, [r3]",
        "b {called}",
        "9:",
        "b {ours}",
        status = const 0xE000_ED28_u32, // CFSR, and HFSR after it
        forced = const 1 << 30,
        undefined = const 1 << 16,
        svc = const 0xdf00,
        udf = const 0xde00,
        udf_at = const UDF,
        // From 1 on. 0 is for whoever wants a fault, and 254 is what the compiler puts where nobody ever gets.
        udfs = const 253,
        none = const 0xb700,
        none_at = const NONE,
        nones = const 512,
        called = sym called,
        ours = sym DefaultHandler,
    )
}
