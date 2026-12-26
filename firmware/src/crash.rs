// SPDX-License-Identifier: GPL-3.0-only

//! What happens when the firmware makes a mistake: it keeps what it was doing in memory that outlives a restart, and starts
//! again. The start tells it. With a probe attached it stops instead, so that somebody can look.

use core::{
    arch::naked_asm,
    mem::MaybeUninit,
    ops::Range,
    panic::PanicInfo,
    ptr::{addr_of, addr_of_mut},
    sync::atomic::{
        AtomicBool,
        Ordering::{Relaxed, SeqCst},
    },
};

use cortex_m::{
    asm, interrupt,
    peripheral::{DCB, MPU, SCB},
};
use embassy_stm32::pac::RCC;
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::Instant;
use oxiflipper_services::{
    Text,
    log::Level,
    record::{self, Cause, Fault, GUARD, Last, Record, Registers, WORDS, trail},
};

use crate::log;

/// Nothing sets it to zero at the start.
#[unsafe(link_section = ".uninit.crash")]
static mut RECORD: MaybeUninit<[u32; WORDS]> = MaybeUninit::uninit();

unsafe extern "C" {
    // From memory.x.
    static _arena_end: u32;
    // From the linker script of cortex-m-rt.
    static __sheap: u32;
    static _stack_start: u32;
    static __stext: u32;
    static __etext: u32;
}

fn guard() -> Range<u32> {
    record::guard(addr_of!(__sheap) as u32)
}

/// Nothing may touch what lies right below the stack, and the null pointer with what is near it. The other regions are
/// for who runs an app: these two have the highest numbers, so they win over them.
pub fn protect(mpu: &mut MPU) {
    const NOTHING_AT_ALL: u32 = 1 << 28;
    const VALID: u32 = 1 << 4;
    /// Everybody else goes by the map that every chip of this kind has.
    const ON_FOR_THE_REST_TOO: u32 = 0b101;
    let regions = [(7, guard().start, GUARD), (6, 0, 1 << 20)];
    for (number, start, size) in regions {
        // SAFETY: no code that is right touches either region.
        unsafe {
            mpu.rbar.write(start | VALID | number);
            mpu.rasr.write(NOTHING_AT_ALL | (size.ilog2() - 1) << 1 | 1);
        }
    }
    // SAFETY: as above.
    unsafe { mpu.ctrl.write(ON_FOR_THE_REST_TOO) };
    asm::dsb();
    asm::isb();
}

static BEFORE: CriticalSectionMutex<Option<(Last, Option<Record>)>> = CriticalSectionMutex::new(None);

/// Finds out how the last run ended. Only the first call after a start finds anything.
#[inline(never)] // Or what the record says about the stack stays in the frame of `main`, and gets into the next one.
pub fn look_back() {
    // SAFETY: only this and `keep` touch it, and nothing runs any more after that one. Any bits are good numbers.
    let kept = unsafe { (*addr_of_mut!(RECORD)).assume_init_mut() };
    let flags = RCC.csr().read();
    RCC.csr().modify(|w| w.set_rmvf(true));
    RCC.csr().modify(|w| w.set_rmvf(false));
    let record = Record::take(kept);
    let last = Last::from_flags(flags.0, record.is_some());
    let record = record.filter(|_| last == Last::Crash);
    BEFORE.lock(|before| *before = Some((last, record)));
}

/// Writes it to the log. It takes more of the stack than a start has to spare, so it is for a task.
#[inline(never)]
pub fn tell() {
    let Some((last, record)) = BEFORE.lock(|before| *before) else { return };
    let level = if matches!(last, Last::Crash | Last::Hang) { Level::Error } else { Level::Info };
    log::say!(level, "start", "{} {}, after {:?}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"), last);
    for line in record.iter().flat_map(Record::lines) {
        log::say!(Level::Error, "crash", "{line}");
    }
}

/// How the last run ended, for the screen that tells it. It is told once.
#[expect(dead_code, reason = "the screen that tells it comes later")]
pub fn last() -> Option<(Last, Option<Record>)> {
    BEFORE.lock(Option::take)
}

/// How much of the stack was never used, in bytes.
fn stack_left() -> u32 {
    /// What cortex-m-rt fills it with at the start.
    const PAINT: u32 = 0xcccc_cccc;
    let end = addr_of!(_stack_start) as u32;
    let words = (guard().end..end).step_by(4);
    // SAFETY: all of it is memory.
    words.take_while(|at| unsafe { (*at as *const u32).read_volatile() } == PAINT).count() as u32 * 4
}

/// What the stack has from here up, if this is in it.
fn stack_from(at: u32) -> impl Iterator<Item = u32> {
    let end = addr_of!(_stack_start) as u32;
    // SAFETY: all of it is memory.
    (at.max(guard().end) & !3..end).step_by(4).map(|at| unsafe { (at as *const u32).read_volatile() })
}

/// The four bytes of code before this address.
fn code_before(address: u32) -> Option<[u16; 2]> {
    let code = addr_of!(__stext) as u32 + 4..=addr_of!(__etext) as u32;
    // SAFETY: both are inside of the code, which is always there to read.
    code.contains(&address).then(|| [4, 2].map(|back| unsafe { ((address - back) as *const u16).read_volatile() }))
}

static IS_SECRET: AtomicBool = AtomicBool::new(false);

/// For work with a secret, which must not get into a record that others read. It has to be short: a crash meanwhile is told
/// without what was in the registers. It may not be in itself.
pub fn without_registers<T>(work: impl FnOnce() -> T) -> T {
    IS_SECRET.store(true, SeqCst);
    let done = work();
    IS_SECRET.store(false, SeqCst);
    done
}

fn keep(cause: Cause, registers: Registers, place: Text<48>, message: Text<96>) -> ! {
    let record = Record {
        cause,
        uptime: Instant::now().as_secs() as u32,
        stack_left: stack_left(),
        registers,
        trail: trail(stack_from(registers.stack), code_before),
        version: Text::from_format(format_args!("{}", env!("CARGO_PKG_VERSION"))),
        place,
        message,
    };
    // SAFETY: see `look_back`.
    record.write(unsafe { (*addr_of_mut!(RECORD)).write([0; WORDS]) });
    asm::dsb();
    while DCB::is_debugger_attached() {
        asm::bkpt();
    }
    SCB::sys_reset()
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    interrupt::disable();
    static IS_SECOND: AtomicBool = AtomicBool::new(false);
    // The log itself can panic, and then it must not be asked again.
    if !IS_SECOND.swap(true, Relaxed) {
        defmt::error!("{}", defmt::Display2Format(info));
    }
    let place = info.location().map_or(Text::EMPTY, |place| {
        // The number has to be there, whatever of the path is.
        let file = Text::<42>::end_of(place.file());
        Text::from_format(format_args!("{file}:{}", place.line()))
    });
    let registers = Registers { stack: cortex_m::register::msp::read(), ..Registers::default() };
    keep(Cause::Panic, registers, place, Text::from_format(format_args!("{}", info.message())))
}

/// Where every fault of the firmware, every interrupt that nobody handles and a hang end up. The faults come from
/// `cage.rs`, which keeps those of an app.
///
/// The stack may be what broke, so nothing goes on it. The end of the arena is the stack from here on, whatever is there,
/// because nobody goes on after this. An app may have made it read-only, and DMA may still write there, so both end first.
#[unsafe(naked)]
#[unsafe(export_name = "DefaultHandler")]
unsafe extern "C" fn fault() {
    naked_asm!(
        "cpsid i",
        // An app can have a stack of its own.
        "tst lr, #4",
        "ite eq",
        "mrseq r0, msp",
        "mrsne r0, psp",
        "movs r2, #0",
        "movw r1, #:lower16:{protection}",
        "movt r1, #:upper16:{protection}",
        "str r2, [r1]",
        // The register that turns a channel on, of each one that both controllers have.
        "movw r1, #:lower16:{first}",
        "movt r1, #:upper16:{first}",
        "movs r3, #{channels}",
        "2:",
        "str r2, [r1, #{second}]",
        "str r2, [r1], #{next}",
        "subs r3, #1",
        "bne 2b",
        "dsb",
        "isb",
        "movw r1, #:lower16:{spare}",
        "movt r1, #:upper16:{spare}",
        "mov sp, r1",
        "push {{r4-r11}}",
        "mov r1, sp",
        "bl {stopped}",
        protection = const 0xE000_ED94_u32, // MPU_CTRL
        first = const 0x4002_0008_u32, // DMA1_CCR1
        second = const 0x400, // from there to the same register of DMA2
        next = const 0x14, // and to the one of the next channel
        channels = const 7,
        spare = sym _arena_end,
        stopped = sym stopped,
    )
}

/// The peripheral of this interrupt is off. `watch.rs` asks for it when the tasks hang.
#[unsafe(naked)]
#[unsafe(export_name = "WWDG")]
unsafe extern "C" fn hung() {
    naked_asm!("b {all}", all = sym fault)
}

/// `frame` is what the core put on the stack: R0 to R3, R12, who called, where it was, and its status.
extern "C" fn stopped(frame: u32, saved: &[u32; 8]) -> ! {
    const HARD_FAULT: u32 = 3;
    const HANG: u32 = 16;
    // SAFETY: reading these registers of the core changes nothing.
    let core = unsafe { &*SCB::PTR };
    let (status, memory, bus) = (core.cfsr.read(), core.mmfar.read(), core.bfar.read());
    let address = match status {
        s if s & 1 << 7 != 0 => Some(memory),
        s if s & 1 << 15 != 0 => Some(bus),
        _ => None,
    };
    let exception: u32;
    // SAFETY: it only reads which interrupt this is.
    unsafe { core::arch::asm!("mrs {}, ipsr", out(reg) exception, options(nomem, nostack, preserves_flags)) };
    let cause = match exception & 0x1ff {
        HANG => Cause::Hang,
        // The ones that are not on end up as this.
        ..=HARD_FAULT => Cause::of_fault(Fault { status, address }, frame, guard()),
        number => Cause::Interrupt(number.saturating_sub(HANG) as u16),
    };

    let mut words = stack_from(frame);
    // Nothing was put there when there was no room for it.
    let has_frame = frame >= guard().end;
    let [r0, r1, r2, r3, r12, caller, at, status] =
        core::array::from_fn(|_| words.next().filter(|_| has_frame).unwrap_or_default());
    let [r4, r5, r6, r7, r8, r9, r10, r11] = *saved;
    let general =
        if IS_SECRET.load(SeqCst) { [0; 13] } else { [r0, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12] };
    keep(cause, Registers { general, stack: frame, caller, at, status }, Text::EMPTY, Text::EMPTY)
}
