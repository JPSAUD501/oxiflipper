// SPDX-License-Identifier: GPL-3.0-only

//! Makes short calls from everywhere that the firmware does: from `main`, from a task, with the interrupts off, with and
//! without floats, and from an interrupt over all of these. What the one who is called finds has to be what `bl` gives it.
//! scripts/calls-test/run.py runs it in the emulator. The table is written by hand here: in the firmware tools/cut does it.

#![no_std]
#![no_main]
#![allow(
    dead_code,
    unused_macros,
    unfulfilled_lint_expectations,
    reason = "it takes the files of the firmware as they are"
)]

use core::{
    arch::{global_asm, naked_asm},
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use cortex_m::interrupt::free;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
    pac::TIM17,
    peripherals, rcc,
};
use oxiflipper_services::Text;
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/clock.rs"]
mod clock;
#[path = "trial/report.rs"]
mod report;
#[path = "../src/semaphore.rs"]
mod semaphore;

use report::Findings;

/// What the one who is called finds, and then what the caller has of it, in the order of the instructions below.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct Found {
    low: [u32; 4],
    r12: u32,
    /// How much lower the stack is than that of the caller.
    stack: u32,
    /// Where it goes back to, counted from the caller.
    back: u32,
    floats: [u32; 16],
    answer: [u32; 2],
    sum: f32,
    /// How many instructions it took.
    time: u32,
}

/// Has to be Thumb code of two or of four bytes that gets to [`witness`].
macro_rules! asks {
    ($($name:ident: $instruction:literal;)*) => {$(
        /// Calls `witness` and comes back with what both sides saw. `floats` are 16, or none.
        #[unsafe(naked)]
        unsafe extern "C" fn $name(found: &mut Found, floats: *const f32) {
            naked_asm!(
                "push {{r4-r10, lr}}",
                "mov r8, r0",
                "mov r9, r1",
                "movw r5, #0x1000",
                "movt r5, #0xe000",
                "cbz r1, 1f",
                "vldmia r1, {{s0-s15}}",
                "1:",
                "movs r0, #10",
                "movs r1, #20",
                "movs r2, #30",
                "movs r3, #40",
                "mov r12, #50",
                // Its address, as LR has it after a call of two bytes.
                "adr.w r10, 2f",
                "adds r10, r10, #1",
                "ldr r4, [r5, #4]",
                $instruction,
                "2:",
                "ldr r5, [r5, #4]",
                "subs r5, r5, r4",
                "ldr r2, [r8, #20]",
                "mov r3, sp",
                "subs r2, r2, r3",
                "str r2, [r8, #20]",
                "ldr r2, [r8, #24]",
                "sub r2, r2, r10",
                "str r2, [r8, #24]",
                "strd r0, r1, [r8, #92]",
                "str r5, [r8, #104]",
                "cmp.w r9, #0",
                "it ne",
                "vstrne s0, [r8, #100]",
                "pop {{r4-r10, pc}}",
                witness = sym witness,
                by_jump = sym by_jump,
                by_svc_jump = sym by_svc_jump,
                by_udf_jump = sym by_udf_jump,
                by_none_jump = sym by_none_jump,
            )
        }
    )*};
}

asks! {
    plain: "bl {witness} @ {by_jump} {by_svc_jump} {by_udf_jump} {by_none_jump}";
    svc: "svc 1 @ {witness} {by_jump} {by_svc_jump} {by_udf_jump} {by_none_jump}";
    udf: "udf 1 @ {witness} {by_jump} {by_svc_jump} {by_udf_jump} {by_none_jump}";
    none: ".inst.n 0xb701 @ {witness} {by_jump} {by_svc_jump} {by_udf_jump} {by_none_jump}";
    plain_jump: "bl {by_jump} @ {witness} {by_svc_jump} {by_udf_jump} {by_none_jump}";
    svc_jump: "bl {by_svc_jump} @ {witness} {by_jump} {by_udf_jump} {by_none_jump}";
    udf_jump: "bl {by_udf_jump} @ {witness} {by_jump} {by_svc_jump} {by_none_jump}";
    none_jump: "bl {by_none_jump} @ {witness} {by_jump} {by_svc_jump} {by_udf_jump}";
}

/// Writes down what it finds, where R8 says, and answers with two numbers and a float. R9 is zero when it has no floats.
#[unsafe(naked)]
unsafe extern "C" fn witness() {
    naked_asm!(
        "push {{r4, r5}}",
        "mov r4, r8",
        "stmia r4!, {{r0-r3, r12}}",
        "add r5, sp, #8",
        "stmia r4!, {{r5, lr}}",
        "cmp.w r9, #0",
        "beq 1f",
        "vstmia r4, {{s0-s15}}",
        "vadd.f32 s0, s0, s1",
        "1:",
        "adds r0, #1",
        "adds r1, #1",
        "pop {{r4, r5}}",
        "bx lr",
    )
}

#[unsafe(naked)]
unsafe extern "C" fn by_jump() {
    naked_asm!("b.w {}", sym witness)
}

#[unsafe(naked)]
unsafe extern "C" fn by_svc_jump() {
    naked_asm!("svc 2")
}

#[unsafe(naked)]
unsafe extern "C" fn by_udf_jump() {
    naked_asm!("udf 2")
}

/// The last one that there is.
#[unsafe(naked)]
unsafe extern "C" fn by_none_jump() {
    naked_asm!(".inst.n 0xb8ff")
}

/// For the interrupt, which shares nothing with the others.
#[unsafe(naked)]
unsafe extern "C" fn twice(number: u32) -> u32 {
    naked_asm!("lsls r0, r0, #1", "bx lr")
}

#[unsafe(naked)]
unsafe extern "C" fn twice_by_svc(number: u32) -> u32 {
    naked_asm!("push {{r3, lr}}", "svc 3", "pop {{r3, pc}}")
}

#[unsafe(naked)]
unsafe extern "C" fn twice_by_udf(number: u32) -> u32 {
    naked_asm!("push {{r3, lr}}", "udf 3", "pop {{r3, pc}}")
}

#[unsafe(naked)]
unsafe extern "C" fn twice_by_none(number: u32) -> u32 {
    naked_asm!("push {{r3, lr}}", ".inst.n 0xb800", "pop {{r3, pc}}")
}

// As tools/cut writes it: a call has the lowest bit, which the address of every function has, and a jump has not.
global_asm!(
    ".section .rodata._short_calls, \"a\", %progbits",
    ".p2align 2",
    ".globl _short_calls",
    "_short_calls:",
    ".word 0, {witness}, {witness} - 1, {twice}",
    ".space 4 * 252",
    ".word 0, {witness}, {witness} - 1, {twice}",
    ".space 4 * 252",
    ".word 0, {witness}",
    ".space 4 * 254",
    ".word {twice}",
    ".space 4 * 254",
    ".word {witness} - 1",
    witness = sym witness,
    twice = sym twice,
);

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

/// How often the interrupt came, and how often a call in it was wrong.
static COUNT: AtomicU32 = AtomicU32::new(0);
static WRONG: AtomicU32 = AtomicU32::new(0);

#[interrupt]
fn TIM1_TRG_COM_TIM17() {
    TIM17.sr().write(|w| w.set_uif(false));
    let count = COUNT.fetch_add(1, Relaxed);
    // SAFETY: they only count.
    let answers = unsafe { [twice_by_svc(count), twice_by_udf(count), twice_by_none(count)] };
    WRONG.fetch_add(answers.iter().filter(|answer| **answer != count * 2).count() as u32, Relaxed);
}

static IS_TASK_DONE: AtomicBool = AtomicBool::new(false);

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = defmt::unwrap!(cortex_m::Peripherals::take());
    core.DCB.enable_trace();
    core.DWT.enable_cycle_counter();
    let _ = clock::start();

    let mut findings = Findings;
    from_everywhere(&mut findings, "main");
    // From here on the core puts the floats aside at once.
    let _seat = cage::start(&mut core.SCB, core.MPU);
    from_everywhere(&mut findings, "main, floats at once");

    interrupt::LCD.set_priority(Priority::P15);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(task(findings)));
    while !IS_TASK_DONE.load(Relaxed) {}

    let mut findings = Findings;
    rcc::enable_and_reset::<peripherals::TIM17>();
    // In no step with what it interrupts.
    TIM17.arr().write(|w| w.set_arr(1009));
    TIM17.dier().write(|w| w.set_uie(true));
    TIM17.cr1().write(|w| w.set_cen(true));
    interrupt::TIM1_TRG_COM_TIM17.set_priority(Priority::P4);
    // SAFETY: its handler is above, and shares only atomics.
    unsafe { interrupt::TIM1_TRG_COM_TIM17.enable() };
    let wanted = [false, true].map(|has_floats| seen(plain, has_floats));
    let mut wrong = 0;
    for round in 0..20_000_u32 {
        let has_floats = round % 2 == 1;
        for how in [svc, udf, none, svc_jump, udf_jump, none_jump] {
            let found = if round % 3 == 0 { free(|_| seen(how, has_floats)) } else { seen(how, has_floats) };
            wrong += u32::from(!is_same(&found, &wanted[usize::from(has_floats)]));
        }
    }
    findings.check("calls that went wrong with an interrupt over them", wrong, 0);
    findings.check("calls that went wrong in that interrupt", WRONG.load(Relaxed), 0);
    findings.is("that interrupt came often", COUNT.load(Relaxed) > 1000);
    findings.end();
    loop {}
}

#[embassy_executor::task]
async fn task(mut findings: Findings) {
    from_everywhere(&mut findings, "task");
    IS_TASK_DONE.store(true, Relaxed);
}

type Ask = unsafe extern "C" fn(&mut Found, *const f32);

fn seen(how: Ask, has_floats: bool) -> Found {
    const FLOATS: [f32; 16] = [0.5, 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12., 13., 14., 15.];
    let mut found = Found::default();
    let floats = if has_floats { FLOATS.as_ptr() } else { core::ptr::null() };
    // SAFETY: `floats` are as many as it takes, or none.
    unsafe { how(&mut found, floats) };
    found
}

/// But for the time.
fn is_same(one: &Found, other: &Found) -> bool {
    let apart = |found: &Found| Found { time: 0, ..*found };
    apart(one) == apart(other)
}

fn from_everywhere(findings: &mut Findings, place: &str) {
    for (is_masked, masked) in [(false, ""), (true, ", masked")] {
        for (has_floats, floats) in [(false, ""), (true, ", with floats")] {
            let ask = |how: Ask| if is_masked { free(|_| seen(how, has_floats)) } else { seen(how, has_floats) };
            let (call, jump) = (ask(plain), ask(plain_jump));
            let mut wrong = 0;
            for (name, how, wanted) in [
                ("svc", svc as Ask, &call),
                ("udf", udf, &call),
                ("none", none, &call),
                ("svc jump", svc_jump, &jump),
                ("udf jump", udf_jump, &jump),
                ("none jump", none_jump, &jump),
            ] {
                let found = ask(how);
                wrong += u32::from(!is_same(&found, wanted));
                if place == "main" && !has_floats {
                    let text = Text::<56>::from_format(format_args!("  instructions more{masked}: {name}"));
                    findings.note(text.as_str(), found.time - wanted.time);
                }
            }
            let text = Text::<56>::from_format(format_args!("wrong calls in {place}{masked}{floats}"));
            findings.check(text.as_str(), wrong, 0);
        }
    }
}
