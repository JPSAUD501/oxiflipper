// SPDX-License-Identifier: GPL-3.0-only

//! Runs code that nobody trusts, below all that the device does: without privileges, with the memory protection around it,
//! and only for as long as a task waits for it. `oxiflipper_sandbox` knows what an app may ask. Here is only the chip: how
//! to get in, and every way out.
//!
//! The app has the thread mode of the core, with a stack of its own. `main` ends up in [`run_next`] when nothing else is to
//! do, and every task and driver is an interrupt over it. So an app that never ends takes time from nobody but itself.
//! What the core does here, and what of it was only seen in an emulator, is in docs/architecture/sandbox.md.

use core::{
    arch::naked_asm,
    cell::{RefCell, UnsafeCell},
    future::poll_fn,
    mem::offset_of,
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
    task::{Poll, Waker},
};

use cortex_m::{
    asm,
    peripheral::{MPU, SCB, scb::SystemHandler},
    register::psp,
};
use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_sandbox::{Access, Cage as Runs, Fault, Left, Placed, Region};

use crate::arena::Block;

/// How long an app may take to answer an event. Whoever pressed a key and saw nothing for so long takes it for broken.
const PATIENCE: Duration = Duration::from_secs(2);
/// What each thing that it asks for takes off that, at least. So one that asks forever ends too.
const PRICE: Duration = Duration::from_micros(100);

/// All that the exceptions below know. There is one app at a time.
#[repr(C)]
struct Context {
    /// [`switch`] is on its way in. Without it an exception that comes too late would go in again.
    enters: u32,
    /// It has to come out, or not go in at all.
    stops: u32,
    /// Why it came out: one of the constants below.
    why: u32,
    /// Where its stack is while it is out, with what the core put there.
    stack: u32,
    /// How to get back to [`switch`].
    back: u32,
    low: [u32; 8],
    floats: [u32; 16],
}

const CALLED: u32 = 0;
const BROKE: u32 = 1;
const TAKEN: u32 = 2;

struct Shared(UnsafeCell<Context>);

// SAFETY: there is one core. A task writes it only while the app is out, or a single word that the exceptions read.
unsafe impl Sync for Shared {}

static CONTEXT: Shared =
    Shared(UnsafeCell::new(Context { enters: 0, stops: 0, why: 0, stack: 0, back: 0, low: [0; _], floats: [0; _] }));

/// Where the stack pointer of the app goes when it is stopped in the middle, because its memory is somebody else's from then
/// on. Nothing is ever read from here.
static NOWHERE: Nowhere = Nowhere(UnsafeCell::new([0; 26]));

#[repr(align(8))]
struct Nowhere(#[expect(dead_code, reason = "only its place matters")] UnsafeCell<[u32; 26]>);

// SAFETY: only the core touches it, when it moves registers for an app that is over.
unsafe impl Sync for Nowhere {}

/// Which piece of work the thread mode has.
struct Turn {
    /// Goes up with each, so that one that is late is not taken for the next.
    number: u32,
    step: Step,
    waker: Option<Waker>,
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Idle,
    Wanted,
    Running,
    Out(Out),
}

#[derive(Clone, Copy, PartialEq)]
enum Out {
    Called,
    Broke(Fault),
    Taken,
}

static TURN: CriticalSectionMutex<RefCell<Turn>> =
    CriticalSectionMutex::new(RefCell::new(Turn { number: 0, step: Step::Idle, waker: None }));

fn turn<T>(work: impl FnOnce(&mut Turn) -> T) -> T {
    TURN.lock(|turn| work(&mut turn.borrow_mut()))
}

/// Whether an app has something to do. When it has not, `main` may sleep, and it asks with the interrupts off, so that it
/// cannot miss it.
pub fn is_wanted() -> bool {
    turn(|turn| turn.step == Step::Wanted)
}

/// Lets the app go on until it comes out, for `main` and nobody else. It does nothing when there is nothing to do.
pub fn run_next() {
    let number = turn(|turn| {
        if turn.step != Step::Wanted {
            return None;
        }
        turn.step = Step::Running;
        // SAFETY: whoever stops the app does it after this, because the interrupts are off.
        unsafe { (&raw mut (*CONTEXT.0.get()).stops).write_volatile(0) };
        Some(turn.number)
    });
    let Some(number) = number else { return };
    // SAFETY: `Cage` made the protection, the stack and the registers ready before it wanted this.
    unsafe { switch() };
    // SAFETY: the exceptions only write it while the app is in.
    let out = match unsafe { (&raw const (*CONTEXT.0.get()).why).read_volatile() } {
        CALLED => Out::Called,
        BROKE => Out::Broke(what_broke()),
        _ => Out::Taken,
    };
    turn(|turn| {
        if (turn.number, turn.step) == (number, Step::Running) {
            turn.step = Step::Out(out);
            if let Some(waker) = turn.waker.take() {
                waker.wake();
            }
        }
    });
}

fn what_broke() -> Fault {
    // SAFETY: these registers say what the last faults were, and forget it when they are written. Every fault of the
    // firmware itself ends it, so this was one of the app.
    unsafe {
        let core = &*SCB::PTR;
        let fault = Fault::from_status(core.cfsr.read(), core.mmfar.read(), core.bfar.read());
        core.cfsr.write(u32::MAX);
        core.hfsr.write(u32::MAX);
        fault
    }
}

/// An app in its place, which runs only while somebody waits for it.
pub struct Cage<'a> {
    memory: Block<'a>,
    desk: Range<usize>,
    /// What is left of [`PATIENCE`].
    left: Duration,
}

static IS_TAKEN: AtomicBool = AtomicBool::new(false);

impl<'a> Cage<'a> {
    /// None when another app is there, or when this one is not where it can be protected. `memory` has what `placed` says.
    pub fn new(mut memory: Block<'a>, placed: &Placed) -> Option<Self> {
        let base = memory.start().addr().get() as u32;
        let regions = placed.regions(base)?;
        if IS_TAKEN.swap(true, Ordering::Relaxed) {
            return None;
        }
        let top = placed.stack.end & !7;
        let stack = top - size_of::<Frame>() as u32;
        let frame = Frame { at: base + placed.entry, status: 1 << 24, ..Frame::EMPTY };
        for (place, word) in memory.bytes()[stack as usize..].as_chunks_mut().0.iter_mut().zip(frame.words()) {
            *place = word.to_le_bytes();
        }
        // SAFETY: there is one `Cage`, so no app is in. If one was stopped just now it never writes any of this.
        unsafe {
            let context = CONTEXT.0.get();
            (*context).stack = base + stack;
            (*context).low = [0; _];
            (*context).floats = [0; _];
        }
        // What was just written has to be there before the core fetches it as code.
        asm::dsb();
        protect(regions);
        Some(Self { memory, desk: placed.desk.start as usize..placed.desk.end as usize, left: Duration::MIN })
    }

    async fn run(&mut self, length: usize) -> Left {
        if let Some(place) = self.frame(0) {
            *place = (length as u32).to_le_bytes();
        }
        let start = Instant::now();
        let out = match select(In::go(), Timer::after(self.left)).await {
            Either::First(out) => out,
            Either::Second(()) => return Left::Hung,
        };
        self.left = self.left.checked_sub(start.elapsed() + PRICE).unwrap_or(Duration::MIN);
        match out {
            Out::Called => {
                let mut register = |at| self.frame(at).map(|bytes| u32::from_le_bytes(*bytes));
                match (register(0), register(1)) {
                    (Some(number), Some(length)) => Left::Called { number, length },
                    _ => Left::Broke(Fault::Stack),
                }
            }
            Out::Broke(fault) => Left::Broke(fault),
            Out::Taken => Left::Hung,
        }
    }

    /// A register that the core put on the stack of the app. The app decides where its stack is, so it may be nowhere.
    fn frame(&mut self, at: usize) -> Option<&mut [u8; 4]> {
        // SAFETY: the app is out.
        let stack = unsafe { (*CONTEXT.0.get()).stack } as usize;
        let start = stack.checked_sub(self.memory.start().addr().get())?.checked_add(4 * at)?;
        self.memory.bytes().get_mut(start..)?.first_chunk_mut()
    }
}

impl Runs for Cage<'_> {
    fn desk(&mut self) -> &mut [u8] {
        &mut self.memory.bytes()[self.desk.clone()]
    }

    async fn call(&mut self, length: usize) -> Left {
        self.left = PATIENCE;
        self.run(length).await
    }

    async fn go_on(&mut self, length: usize) -> Left {
        self.run(length).await
    }
}

impl Drop for Cage<'_> {
    fn drop(&mut self) {
        // Whoever waited for it was dropped before this, so the app does not run any more. The memory goes after it.
        protect([None; _]);
        IS_TAKEN.store(false, Ordering::Relaxed);
    }
}

/// What the core takes from the stack as it goes in.
#[repr(C)]
struct Frame {
    /// R0 to R3, R12, and who called.
    registers: [u32; 6],
    at: u32,
    status: u32,
    /// S0 to S15, their status, and one that is not used. The app always has them, or it would find what the firmware last
    /// calculated.
    floats: [u32; 18],
}

impl Frame {
    const EMPTY: Self = Self { registers: [0; _], at: 0, status: 0, floats: [0; _] };

    fn words(self) -> impl Iterator<Item = u32> {
        self.registers.into_iter().chain([self.at, self.status]).chain(self.floats)
    }
}

/// The app is in for as long as this is there.
struct In {
    number: u32,
}

impl In {
    async fn go() -> Out {
        let this = turn(|turn| {
            turn.number = turn.number.wrapping_add(1);
            turn.step = Step::Wanted;
            Self { number: turn.number }
        });
        // This is a task, so an interrupt. `main` wakes up when it ends.
        poll_fn(|context| {
            turn(|turn| match turn.step {
                Step::Out(out) if turn.number == this.number => {
                    turn.step = Step::Idle;
                    Poll::Ready(out)
                }
                _ => {
                    turn.waker = Some(context.waker().clone());
                    Poll::Pending
                }
            })
        })
        .await
    }
}

impl Drop for In {
    fn drop(&mut self) {
        turn(|turn| {
            let is_in = turn.step == Step::Running;
            turn.step = Step::Idle;
            turn.waker = None;
            if is_in {
                // SAFETY: this is an interrupt over the app, which gets no further: the exception that takes it out is next
                // in line. From here on nothing uses its stack, whatever the core does on the way there.
                unsafe {
                    (&raw mut (*CONTEXT.0.get()).stops).write_volatile(1);
                    psp::write((&raw const NOWHERE).addr() as u32);
                }
                SCB::set_pendsv();
            }
        });
    }
}

/// Once, before the first app: what the core has to be told.
pub fn start(core: &mut SCB) {
    /// The registers for floats go to the stack with the others, and not when somebody else needs them. The stack is the
    /// app's, and whoever that is could not say what went wrong there.
    const NOT_LATER: u32 = !(1 << 30);
    const FPCCR: *mut u32 = 0xE000_EF34 as *mut u32;
    // SAFETY: `PendSV` waits for the tasks, as the tasks wait for all else. The register is only read by the core.
    unsafe {
        core.set_priority(SystemHandler::PendSV, 0xF0);
        FPCCR.write_volatile(FPCCR.read_volatile() & NOT_LATER);
    }
}

/// Gives the regions to the chip. The other two are left for the firmware itself.
fn protect(regions: [Option<(Region, Access)>; 6]) {
    const VALID: u32 = 1 << 4;
    /// Normal memory that is inside of the chip.
    const INSIDE: u32 = 0b110 << 16;
    const READ_AND_WRITE: u32 = 0b011 << 24 | 1 << 28;
    const READ_AND_RUN: u32 = 0b110 << 24;
    /// The firmware goes on as if there was no protection, wherever there is no region.
    const ON: u32 = 0b101;
    asm::dmb();
    for (number, region) in (0..).zip(regions) {
        let (start, attributes) = match region {
            None => (0, 0),
            Some((Region { start, size, left_out }, access)) => {
                let access = match access {
                    Access::Data => READ_AND_WRITE,
                    Access::Code => READ_AND_RUN,
                };
                (start, access | INSIDE | u32::from(left_out) << 8 | (size.ilog2() - 1) << 1 | 1)
            }
        };
        // SAFETY: a region only takes something from the firmware that it does not do: to run what is data, and to write
        // code. Its memory belongs to the app until they are gone again.
        unsafe {
            let chip = &*MPU::PTR;
            chip.rbar.write(start | VALID | number);
            chip.rasr.write(attributes);
        }
    }
    // SAFETY: as above.
    unsafe { (*MPU::PTR).ctrl.write(ON) };
    asm::dsb();
    asm::isb();
}

/// Goes into the app, and comes back when it is out.
///
/// # Safety
///
/// It is only for `main`, and `CONTEXT` has to say where the app is.
#[unsafe(naked)]
unsafe extern "C" fn switch() {
    naked_asm!(
        "push {{r3-r11, lr}}",
        "vpush {{s16-s31}}",
        "movw r2, #:lower16:{context}",
        "movt r2, #:upper16:{context}",
        "movs r0, #1",
        "str r0, [r2, #{enters}]",
        "svc 0",
        "vpop {{s16-s31}}",
        "pop {{r3-r11, pc}}",
        context = sym CONTEXT,
        enters = const offset_of!(Context, enters),
    )
}

/// The way in, and the way out that the app chooses.
#[unsafe(naked)]
#[unsafe(export_name = "SVCall")]
unsafe extern "C" fn called() {
    naked_asm!(
        "movw r2, #:lower16:{context}",
        "movt r2, #:upper16:{context}",
        // Whether the one who called has the stack of the app.
        "tst lr, #4",
        "bne 2f",
        // From `switch`, or late, from an app that broke as it called.
        "ldr r0, [r2, #{enters}]",
        "cbz r0, 3f",
        "movs r0, #0",
        "str r0, [r2, #{enters}]",
        "str lr, [r2, #{back}]",
        "movs r0, #{taken}",
        "str r0, [r2, #{why}]",
        "ldr r0, [r2, #{stops}]",
        "cbnz r0, 3f",
        "ldr r0, [r2, #{stack}]",
        "msr psp, r0",
        "add r0, r2, #{low}",
        "ldmia r0!, {{r4-r11}}",
        "vldmia r0, {{s16-s31}}",
        "mrs r0, control",
        "orr r0, r0, #1",
        "msr control, r0",
        "isb",
        // To thread mode, with its own stack and with floats there.
        "mvn lr, #0x12",
        "3:",
        "dsb",
        "bx lr",
        "2:",
        "mrs r0, psp",
        "str r0, [r2, #{stack}]",
        "add r0, r2, #{low}",
        "stmia r0!, {{r4-r11}}",
        "vstmia r0, {{s16-s31}}",
        "movs r3, #{called}",
        "b {leave}",
        context = sym CONTEXT,
        enters = const offset_of!(Context, enters),
        stops = const offset_of!(Context, stops),
        why = const offset_of!(Context, why),
        stack = const offset_of!(Context, stack),
        back = const offset_of!(Context, back),
        low = const offset_of!(Context, low),
        taken = const TAKEN,
        called = const CALLED,
        leave = sym leave,
    )
}

/// Ends the exception as if `switch` had made it. `r2` has the context, and `r3` why.
#[unsafe(naked)]
unsafe extern "C" fn leave() {
    naked_asm!(
        "str r3, [r2, #{why}]",
        "mrs r0, control",
        "bic r0, r0, #1",
        "msr control, r0",
        "isb",
        "ldr lr, [r2, #{back}]",
        "dsb",
        "bx lr",
        why = const offset_of!(Context, why),
        back = const offset_of!(Context, back),
    )
}

/// Every kind of fault ends up here, because the others are off. One of the app only takes the app out.
#[unsafe(naked)]
#[unsafe(export_name = "HardFault")]
unsafe extern "C" fn broke() {
    unsafe extern "C" {
        fn DefaultHandler();
    }
    naked_asm!(
        "tst lr, #4",
        "beq {ours}",
        "movw r2, #:lower16:{context}",
        "movt r2, #:upper16:{context}",
        "movs r3, #{broke}",
        "b {leave}",
        ours = sym DefaultHandler,
        context = sym CONTEXT,
        broke = const BROKE,
        leave = sym leave,
    )
}

/// Takes the app out in the middle of whatever it does. It waits until every task is done.
#[unsafe(naked)]
#[unsafe(export_name = "PendSV")]
unsafe extern "C" fn taken() {
    naked_asm!(
        "tst lr, #4",
        "beq 2f",
        "movw r2, #:lower16:{context}",
        "movt r2, #:upper16:{context}",
        "ldr r0, [r2, #{stops}]",
        "cbz r0, 2f",
        "movs r3, #{taken}",
        "b {leave}",
        "2:",
        "bx lr",
        context = sym CONTEXT,
        stops = const offset_of!(Context, stops),
        taken = const TAKEN,
        leave = sym leave,
    )
}
