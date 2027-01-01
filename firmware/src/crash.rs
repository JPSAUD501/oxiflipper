// SPDX-License-Identifier: GPL-3.0-only

//! What happens when the firmware makes a mistake: it keeps what it was doing in memory that outlives a restart, and starts
//! again. The start tells it, and it stays there until `platform/home.rs` has it on the card. With a probe attached it
//! stops instead, so that somebody can look.

use core::{
    arch::naked_asm,
    mem::MaybeUninit,
    ops::Range,
    panic::PanicInfo,
    ptr::{addr_of, addr_of_mut},
    sync::atomic::{AtomicBool, Ordering::SeqCst},
};

use cortex_m::{
    asm, interrupt,
    peripheral::{DCB, MPU, SCB},
};
use embassy_stm32::pac::{PWR, RCC};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::Instant;
use oxiflipper_modules::callers;
use oxiflipper_services::{
    Text,
    calendar::Stamp,
    log::Level,
    record::{self, Cause, DEPTH, Fault, Found, GUARD, Last, RadioCore, Record, Registers, WORDS},
};

use crate::{
    arena::{self, code_with},
    calendar, log, restart,
};

/// Nothing sets it to zero at the start.
#[unsafe(link_section = ".uninit.crash")]
static mut RECORD: MaybeUninit<[u32; WORDS]> = MaybeUninit::uninit();

unsafe extern "C" {
    // From memory.x.
    static _arena_end: u32;
    static _cold_start: u32;
    static _cold_end: u32;
    static _build_id: [u32; 5];
    static _card_stack: u32;
    static _card_stack_end: u32;
    // From the linker script of cortex-m-rt.
    static __sheap: u32;
    static _stack_start: u32;
    static __stext: u32;
}

fn guard() -> Range<u32> {
    record::guard(addr_of!(__sheap) as u32)
}

/// The stack of `main` and of every task.
fn tasks() -> Range<u32> {
    guard().end..addr_of!(_stack_start) as u32
}

/// The one of the card, which is the first thing in the memory, or the other.
fn stack_of(at: u32) -> Range<u32> {
    let card = addr_of!(_card_stack) as u32..addr_of!(_card_stack_end) as u32;
    if at < card.end { card } else { tasks() }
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

/// How the last run ended, until somebody took it.
static BEFORE: CriticalSectionMutex<Option<Last>> = CriticalSectionMutex::new(None);

/// The record as it is now.
fn with_record<T>(act: impl FnOnce(&mut [u32; WORDS]) -> T) -> T {
    // SAFETY: only this and `keep` touch it, no call of this is inside of another, and nothing runs any more after `keep`.
    // Any bits are good numbers.
    interrupt::free(|_| act(unsafe { (*addr_of_mut!(RECORD)).assume_init_mut() }))
}

/// Finds out how the last run ended. Only the first call after a start finds anything.
#[inline(never)] // Or what the record says about the stack stays in the frame of `main`, and gets into the next one.
pub fn look_back() {
    let flags = RCC.csr().read();
    RCC.csr().modify(|w| w.set_rmvf(true));
    RCC.csr().modify(|w| w.set_rmvf(false));
    let last = with_record(|words| {
        let last = Last::from_flags(flags.0, matches!(Record::find(words), Some(Found::New(_))));
        match last {
            // Whatever it seems to say.
            Last::Off => Record::is_written(words),
            Last::Hang => Record::of_a_silent_hang(version()).write(words),
            Last::Restart | Last::Reset | Last::Crash => {}
        }
        last
    });
    BEFORE.lock(|before| *before = Some(last));
}

fn version() -> Text<16> {
    Text::from_format(format_args!("{}", env!("CARGO_PKG_VERSION")))
}

/// The first bytes of what the linker made of all that is in this program.
fn build() -> u32 {
    // SAFETY: it is a note of ELF: three numbers and the name, which is `GNU` and a zero, and then that.
    u32::from_be(unsafe { (*addr_of!(_build_id))[4] })
}

/// Writes it to the log, and gives the record its date, so it comes after the calendar has it. It takes more of the stack
/// than a start has to spare, so it is for a task.
#[inline(never)]
pub fn tell() {
    let Some(last) = BEFORE.lock(|before| *before) else { return };
    let level = if matches!(last, Last::Crash | Last::Hang) { Level::Error } else { Level::Info };
    log::say!(level, "start", "{} {}, after {:?}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"), last);
    if let Some(Found::New(record)) = with_record(|words| Record::find(words)) {
        for line in record.lines() {
            log::say!(Level::Error, "crash", "{line}");
        }
    }
    let now = calendar::now();
    with_record(|words| Record::is_told(words, now));
}

/// How the last run ended, for the screen that tells it. It is told once.
#[allow(dead_code, reason = "nobody opens home yet")]
pub fn last() -> Option<Last> {
    BEFORE.lock(Option::take)
}

/// The record that no file has yet, of this start or of one before it, and when it was told.
#[allow(dead_code, reason = "nobody opens home yet")]
pub fn waiting() -> Option<(Record, Stamp)> {
    match with_record(|words| Record::find(words))? {
        Found::New(record) => Some((record, calendar::now())),
        Found::Waiting(record, when) => Some((record, when)),
    }
}

/// A file has it.
#[allow(dead_code, reason = "nobody opens home yet")]
pub fn is_written() {
    with_record(Record::is_written);
}

/// What the device is doing, for the record: the screen that is on, or the work.
static DOING: CriticalSectionMutex<&'static str> = CriticalSectionMutex::new("");

#[allow(dead_code, reason = "nobody opens an area yet")]
pub fn doing(what: &'static str) {
    DOING.lock(|doing| *doing = what);
}

/// Whatever else stopped, this can still be read.
fn radio_core() -> RadioCore {
    /// The start of what both cores see, as in memory.x. ST's core leaves the mark there and then its address, when it
    /// stops by a mistake of its own (Read in upstream's `ble_glue.c`).
    const SHARED: *const [u32; 2] = 0x2003_0000 as _;
    const MARK: u32 = 0x1170_FD0F;
    // SAFETY: it is memory that is always there.
    let [mark, at] = unsafe { SHARED.read_volatile() };
    match PWR.cr4().read().c2boot() {
        false => RadioCore::Off,
        true if mark == MARK => RadioCore::Stopped(at),
        true => RadioCore::Running,
    }
}

/// The deepest that the stack ever went, and all of it, in bytes. Every task and `main` are on the same one.
#[expect(dead_code, reason = "no test is opened yet")]
pub fn stack() -> (u32, u32) {
    used(tasks())
}

/// The same for the stack of the card, once something was asked of that.
#[allow(dead_code, reason = "only a trial asks")]
pub fn card_stack() -> (u32, u32) {
    used(stack_of(0))
}

fn used(stack: Range<u32>) -> (u32, u32) {
    let all = stack.len() as u32;
    (all - left(stack), all)
}

/// How much of the stack was never used, in bytes.
#[allow(dead_code, reason = "only a trial asks")]
pub fn stack_left() -> u32 {
    left(tasks())
}

fn left(stack: Range<u32>) -> u32 {
    /// What cortex-m-rt fills it with at the start, and `fiber.rs` the one of the card.
    const PAINT: u32 = 0xcccc_cccc;
    // SAFETY: all of it is memory.
    stack.step_by(4).take_while(|at| unsafe { (*at as *const u32).read_volatile() } == PAINT).count() as u32 * 4
}

/// What the stack has from here up, if this is in it.
fn stack_from(at: u32) -> impl Iterator<Item = u32> {
    let Range { start, end } = stack_of(at);
    // SAFETY: all of it is memory.
    (at.max(start) & !3..end).step_by(4).map(|at| unsafe { (at as *const u32).read_volatile() })
}

/// The code that is in the flash. The cold functions are at its end.
fn own_code() -> Range<u32> {
    addr_of!(__stext) as u32..addr_of!(_cold_end) as u32
}

/// The four bytes before this address, when that is in code.
fn code_before(address: u32) -> Option<[u16; 2]> {
    let start = address.checked_sub(4)?;
    let is_code = own_code().contains(&start) || code_with(start).is_some();
    // SAFETY: the flash is always there to read, and a part for as long as `code_with` finds it.
    is_code.then(|| [start, start + 2].map(|half| unsafe { (half as *const u16).read_volatile() }))
}

/// Whether this is in a function that is only called when something is wrong.
fn is_cold(address: u32) -> bool {
    match code_with(address) {
        Some(code) => address - code.start < code.part.cold,
        None => (addr_of!(_cold_start) as u32..addr_of!(_cold_end) as u32).contains(&address),
    }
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

/// Where it was, and in `trail` who called whom.
#[inline(never)] // Or what it needs is on the stack below the record, for as long as that is written.
fn find(cause: Cause, registers: &Registers, trail: &mut [u32; DEPTH]) -> Text<48> {
    trail.iter_mut().zip(callers(stack_from(registers.stack), code_before)).for_each(|(to, from)| *to = from);
    let at = match cause {
        // The call is right before where it would have gone on.
        Cause::Panic => {
            trail.iter().map(|caller| (caller & !1).saturating_sub(2)).find(|at| !is_cold(*at)).unwrap_or(0)
        }
        _ => registers.at,
    };
    // The part that it is in, or else the last one that called something of the firmware. The memory of a part is another
    // one each time, so its addresses count from its start.
    let part = [at, registers.caller].into_iter().chain(trail.iter().copied()).find_map(code_with);
    let in_part = |at| code_with(at).filter(|code| part.is_some_and(|part| part.start == code.start));
    let told = |at| in_part(at).map_or(at, |code| at - code.start);
    trail.iter_mut().for_each(|caller| *caller = told(*caller));
    let name = part.map_or("", |code| code.part.name.trim_end_matches(".mod"));
    let space = if name.is_empty() { "" } else { " " };
    Text::from_format(format_args!("{:08x}{space}{name}", told(at)))
}

fn keep(cause: Cause, registers: Registers) -> ! {
    let mut trail = [0; DEPTH];
    let place = find(cause, &registers, &mut trail);
    let record = Record {
        cause,
        uptime: Instant::now().as_secs() as u32,
        stack_left: left(stack_of(registers.stack)),
        registers,
        trail,
        version: version(),
        build: build(),
        place,
        message: Text::EMPTY,
        doing: Text::from_format(format_args!("{}", DOING.lock(|doing| *doing))),
        memory_left: arena::free_at_last(),
        radio_core: radio_core(),
    };
    // SAFETY: see `with_record`.
    record.write(unsafe { (*addr_of_mut!(RECORD)).write([0; WORDS]) });
    asm::dsb();
    while DCB::is_debugger_attached() {
        asm::bkpt();
    }
    restart::after_a_crash()
}

/// Whoever reads the `PanicInfo` brings the path of every file with a panic into the flash, and the code that puts together
/// what each says. The callers on the stack say where it was: see docs/architecture/hardware.md, "What went wrong".
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    interrupt::disable();
    panicked(cortex_m::register::msp::read())
}

/// Not in the frame of the handler, whose place on the stack can still have callers from calls that had ended.
#[inline(never)]
fn panicked(stack: u32) -> ! {
    keep(Cause::Panic, Registers { stack, ..Registers::default() })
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
    let stack = stack_of(frame);
    let cause = match exception & 0x1ff {
        HANG => Cause::Hang,
        // The ones that are not on end up as this.
        ..=HARD_FAULT => Cause::of_fault(Fault { status, address }, frame, stack.start - GUARD..stack.start),
        number => Cause::Interrupt(number.saturating_sub(HANG) as u16),
    };

    let mut words = stack_from(frame);
    // Nothing was put there when there was no room for it.
    let has_frame = frame >= stack.start;
    let [r0, r1, r2, r3, r12, caller, at, status] =
        core::array::from_fn(|_| words.next().filter(|_| has_frame).unwrap_or_default());
    let [r4, r5, r6, r7, r8, r9, r10, r11] = *saved;
    let general =
        if IS_SECRET.load(SeqCst) { [0; 13] } else { [r0, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12] };
    keep(cause, Registers { general, stack: frame, caller, at, status })
}
