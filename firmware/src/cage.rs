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

// Here, so that whoever takes this file has both.
#[path = "short.rs"]
mod short;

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
    /// What the core said of its fault: the status, and the two addresses that may be right. They are put aside at once,
    /// because the next fault can be a short call of a task.
    fault: [u32; 3],
    low: [u32; 8],
    floats: [u32; 16],
}

const CALLED: u32 = 0;
const BROKE: u32 = 1;
const TAKEN: u32 = 2;

struct Shared(UnsafeCell<Context>);

// SAFETY: there is one core. A task writes it only while the app is out, or a single word that the exceptions read.
unsafe impl Sync for Shared {}

static CONTEXT: Shared = Shared(UnsafeCell::new(Context {
    enters: 0,
    stops: 0,
    why: 0,
    stack: 0,
    back: 0,
    fault: [0; _],
    low: [0; _],
    floats: [0; _],
}));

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
        // SAFETY: as above.
        BROKE => Out::Broke(unsafe { what_broke() }),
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

/// # Safety
///
/// The app has to be out.
unsafe fn what_broke() -> Fault {
    // SAFETY: as it says above.
    let [status, memory, bus] = unsafe { (*CONTEXT.0.get()).fault };
    Fault::from_status(status, memory, bus)
}

/// An app in its place, which runs only while somebody waits for it.
pub struct Cage<'a> {
    memory: Block<'a>,
    desk: Range<usize>,
    /// How it goes on, and where on its stack the core takes that from.
    frame: Frame,
    stack: usize,
    /// What is left of [`PATIENCE`].
    left: Duration,
    seat: &'a mut Seat,
}

/// The one place where an app can be, because there is one memory protection. Whoever opens an app lends it, so there is
/// never a second one.
pub struct Seat(MPU);

impl<'a> Cage<'a> {
    /// `memory` has what `placed` says. None when it is not where it can be protected, which it always is when it was asked
    /// for with [`Package::memory`](oxiflipper_sandbox::Package::memory).
    pub fn new(seat: &'a mut Seat, memory: Block<'a>, placed: &Placed) -> Option<Self> {
        let base = memory.start().addr().get() as u32;
        let regions = placed.regions(base)?;
        // SAFETY: there is one `Cage`, so no app is in. If one was stopped just now it never writes any of this.
        unsafe {
            let context = CONTEXT.0.get();
            (*context).low = [0; _];
            (*context).floats = [0; _];
        }
        // What the loader wrote has to be there before the core fetches it as code.
        asm::dsb();
        seat.protect(regions);
        Some(Self {
            memory,
            desk: placed.desk.start as usize..placed.desk.end as usize,
            frame: Frame { at: base + placed.entry, status: 1 << 24, ..Frame::EMPTY },
            stack: (placed.stack.end & !7) as usize - size_of::<Frame>(),
            left: Duration::MIN,
            seat,
        })
    }

    async fn run(&mut self, length: usize) -> Left {
        self.frame.registers[0] = length as u32;
        if self.give_back().is_none() {
            return Left::Broke(Fault::Stack);
        }
        let start = Instant::now();
        let out = match select(In::go(), Timer::after(self.left)).await {
            Either::First(out) => out,
            Either::Second(()) => return Left::Hung,
        };
        self.left = self.left.checked_sub(start.elapsed() + PRICE).unwrap_or(Duration::MIN);
        match out {
            Out::Called => match self.keep() {
                Some(Frame { registers: [number, length, ..], .. }) => Left::Called { number, length },
                None => Left::Broke(Fault::Stack),
            },
            Out::Broke(fault) => Left::Broke(fault),
            Out::Taken => Left::Hung,
        }
    }

    /// Copies what the core put on the stack of the app as it came out, before anything else is written there.
    ///
    /// The app decides where its stack is, and may have it on the desk, under the answer that it asks for. The core believes
    /// what it takes back: with another number of an exception in its status, the fault would be one of the firmware.
    fn keep(&mut self) -> Option<Frame> {
        // SAFETY: the app is out.
        let stack = unsafe { (*CONTEXT.0.get()).stack } as usize;
        self.stack = stack.checked_sub(self.memory.start().addr().get())?;
        let bytes = self.memory.bytes().get(self.stack..)?.first_chunk::<{ size_of::<Frame>() }>()?;
        self.frame = Frame::from_words(bytes.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)));
        Some(self.frame)
    }

    /// Puts it back, as the last thing that is written there before the app goes on.
    fn give_back(&mut self) -> Option<()> {
        let place = self.memory.bytes().get_mut(self.stack..)?.first_chunk_mut::<{ size_of::<Frame>() }>()?;
        for (place, word) in place.as_chunks_mut().0.iter_mut().zip(self.frame.words()) {
            *place = word.to_le_bytes();
        }
        // SAFETY: the app is out.
        unsafe { (*CONTEXT.0.get()).stack = (self.memory.start().addr().get() + self.stack) as u32 };
        Some(())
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
        self.seat.protect([None; _]);
    }
}

/// What the core puts on the stack as the app comes out, and takes from there as it goes in.
#[derive(Clone, Copy)]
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

    fn from_words(mut words: impl Iterator<Item = u32>) -> Self {
        let mut next = || words.next().unwrap_or_default();
        Self {
            registers: core::array::from_fn(|_| next()),
            at: next(),
            status: next(),
            floats: core::array::from_fn(|_| next()),
        }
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
pub fn start(core: &mut SCB, protection: MPU) -> Seat {
    /// The registers for floats go to the stack with the others, and not when somebody else needs them. The stack is the
    /// app's, and whoever that is could not say what went wrong there.
    const NOT_LATER: u32 = !(1 << 30);
    const FPCCR: *mut u32 = 0xE000_EF34 as *mut u32;
    // SAFETY: `PendSV` waits for the tasks, as the tasks wait for all else. The register is only read by the core.
    unsafe {
        core.set_priority(SystemHandler::PendSV, 0xF0);
        FPCCR.write_volatile(FPCCR.read_volatile() & NOT_LATER);
    }
    Seat(protection)
}

impl Seat {
    /// Gives the regions to the chip. The other two are left for the firmware itself.
    fn protect(&mut self, regions: [Option<(Region, Access)>; 6]) {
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
                self.0.rbar.write(start | VALID | number);
                self.0.rasr.write(attributes);
            }
        }
        // SAFETY: as above.
        unsafe { self.0.ctrl.write(ON) };
        asm::dsb();
        asm::isb();
    }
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
        // Whether the one who called has the stack of the app. That one gets no further than this, whatever its number.
        "tst lr, #4",
        "bne 2f",
        // The firmware calls a function of its own, unless it is 0. So it is from `switch`, and also when it comes late, from
        // an app that broke as it called: then the stack is what `switch` left.
        "ldr r1, [sp, #24]",
        "ldrb r0, [r1, #-2]",
        "cbz r0, 1f",
        "b {short}",
        "1:",
        "movw r2, #:lower16:{context}",
        "movt r2, #:upper16:{context}",
        // The late one.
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
        "movw r2, #:lower16:{context}",
        "movt r2, #:upper16:{context}",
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
        short = sym short::called,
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

/// Every kind of fault ends up here, because the others are off. One of the app only takes the app out. Any other is a short
/// call or a mistake of ours.
#[unsafe(naked)]
#[unsafe(export_name = "HardFault")]
unsafe extern "C" fn broke() {
    naked_asm!(
        "tst lr, #4",
        "beq {ours}",
        "movw r2, #:lower16:{context}",
        "movt r2, #:upper16:{context}",
        "movw r0, #:lower16:{status}",
        "movt r0, #:upper16:{status}",
        "ldr r1, [r0]",
        "ldrd r3, r12, [r0, #12]",
        "str r1, [r2, #{fault}]",
        "strd r3, r12, [r2, #{fault} + 4]",
        // It forgets what is written.
        "str r1, [r0]",
        "movs r3, #{broke}",
        "b {leave}",
        ours = sym short::broke,
        context = sym CONTEXT,
        status = const 0xE000_ED28_u32, // CFSR, and 12 bytes after it MMFAR and BFAR
        fault = const offset_of!(Context, fault),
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
