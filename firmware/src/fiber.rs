// SPDX-License-Identifier: GPL-3.0-only

//! The stack that the code of the card has for itself.
//!
//! The storage is plain code, and it stands wherever it has to wait for the card, with all that it has on its stack. So it
//! has one of its own: where it waits, the task that asked goes back to the executor, and the others run. One call of the
//! storage at a time is on it.
//!
//! It is the first thing in the memory. Nothing is below that, so the chip itself stops a call that goes too deep.

use core::{
    arch::naked_asm,
    cell::{Cell, UnsafeCell},
    pin::{Pin, pin},
    ptr::{NonNull, null_mut},
    task::{Context, Poll, Waker},
};

use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};
use oxiflipper_storage::Fault;

/// In words. `cargo budget` says what it needs. A disk image needs most: the card answers on top of the call of the image.
const SIZE: usize = 7_040 / 4;

/// What cortex-m-rt fills the other stack with at the start. `crash.rs` counts what is left of it.
const PAINT: u32 = 0xcccc_cccc;

#[repr(C, align(8))]
struct Stack(UnsafeCell<[u32; SIZE]>);

// SAFETY: only `begin` touches it from outside, when no call is on it.
unsafe impl Sync for Stack {}

/// memory.x puts it at the start. What is in it at first does not count.
#[unsafe(link_section = ".card_stack")]
static STACK: Stack = Stack(UnsafeCell::new([PAINT; SIZE]));

type Work<'w> = &'w mut (dyn FnMut() + 'w);

struct Fiber {
    /// Where the stack was left that does not run now: the one here, or the one of the tasks.
    other: Cell<*mut u32>,
    work: Cell<*mut Work<'static>>,
    is_done: Cell<bool>,
    /// Of the task that waits for the call. There is none when that one went away.
    waker: Cell<Option<NonNull<Waker>>>,
}

// SAFETY: everything that asks for the card is a task of the one executor, and none of those runs over another. An interrupt
// that is more urgent can run while a call is on the stack, and puts what it needs there as it would anywhere, but none
// of them asks for the card.
unsafe impl Sync for Fiber {}

static FIBER: Fiber = Fiber {
    other: Cell::new(null_mut()),
    work: Cell::new(null_mut()),
    is_done: Cell::new(false),
    waker: Cell::new(None),
};

static TURN: Mutex<CriticalSectionRawMutex, ()> = Mutex::new(());

/// Runs a call of the storage on the stack here. When this is dropped before the end, the call goes on at once and
/// without the card, to clean up behind it: each [`wait`] of it is [`Fault::Stopped`].
pub async fn run<T>(work: impl FnOnce() -> T) -> T {
    let (mut work, mut done) = (Some(work), None);
    ride(&mut || done = work.take().map(|work| work())).await;
    defmt::unwrap!(done)
}

async fn ride(mut work: Work<'_>) {
    let _turn = TURN.lock().await;
    Ride { work: &mut work, is_on: false }.await;
}

/// Waits inside of [`run`], while the other tasks go on.
pub fn wait<F: Future>(future: F) -> Result<F::Output, Fault> {
    let mut future = pin!(future);
    loop {
        // Not from one round to the next: each turn of the task can bring another.
        let waker = FIBER.waker.get().ok_or(Fault::Stopped)?;
        // SAFETY: `go` has it until this changes back, and it is not used after that.
        let waker = unsafe { waker.as_ref() };
        if let Poll::Ready(done) = future.as_mut().poll(&mut Context::from_waker(waker)) {
            return Ok(done);
        }
        leave();
    }
}

/// Goes back to the task, until that is polled again. `cargo budget` knows by this who is on the stack here.
#[inline(never)]
fn leave() {
    // SAFETY: only `wait` calls it, and there was a waker then. So this is on the stack here, and the other one waits in
    // `go`.
    unsafe { change(FIBER.other.as_ptr()) };
}

/// A call on its way. It is on the stack only while this is there: it borrows from whoever has this.
struct Ride<'r, 'w> {
    work: &'r mut Work<'w>,
    is_on: bool,
}

impl Ride<'_, '_> {
    /// Goes on with it until it waits or is done, which this says.
    fn go(&mut self, waker: Option<&Waker>) -> bool {
        if !self.is_on {
            begin((&raw mut *self.work).cast());
            self.is_on = true;
        }
        FIBER.waker.set(waker.map(NonNull::from));
        // SAFETY: the other stack is one that `begin` made or that `wait` left, and it is still as it was then. All that the
        // call borrows is there, because it is over before this is dropped.
        unsafe { change(FIBER.other.as_ptr()) };
        FIBER.waker.set(None);
        self.is_on = !FIBER.is_done.get();
        !self.is_on
    }
}

impl Future for Ride<'_, '_> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.go(Some(cx.waker())) { Poll::Ready(()) } else { Poll::Pending }
    }
}

impl Drop for Ride<'_, '_> {
    fn drop(&mut self) {
        while self.is_on && !self.go(None) {}
    }
}

/// Makes the stack as if [`enter`] had called [`change`] at its start.
fn begin(work: *mut Work<'static>) {
    /// What `change` takes from a stack: sixteen floats, eight registers and where it goes on.
    const FRAME: usize = 16 + 8 + 1;
    let stack: *mut u32 = STACK.0.get().cast();
    if FIBER.other.get().is_null() {
        // SAFETY: it is all of the stack, which nobody used yet.
        (0..SIZE).for_each(|word| unsafe { stack.add(word).write_volatile(PAINT) });
    }
    // SAFETY: both are inside of the stack, and no call is on it.
    let frame = unsafe {
        stack.add(SIZE - 1).write_volatile(enter as extern "C" fn() -> ! as usize as u32);
        stack.add(SIZE - FRAME)
    };
    FIBER.other.set(frame);
    FIBER.work.set(work);
    FIBER.is_done.set(false);
}

extern "C" fn enter() -> ! {
    // SAFETY: `begin` got it from a `Ride`, which is there until the call is done.
    unsafe { (*FIBER.work.get())() };
    FIBER.is_done.set(true);
    loop {
        // SAFETY: the other stack waits in `go`, and nobody comes back here, because `begin` makes this one anew.
        unsafe { change(FIBER.other.as_ptr()) };
    }
}

/// Leaves this stack, and goes on with the one that `other` says. That is this one from then on, for the way back.
///
/// # Safety
///
/// `other` has to say where this function left a stack, and nothing may have changed that since.
///
/// It holds because it is a call as any other for both sides. What a function has to give back as it was, R4 to R11 and
/// S16 to S31, is on the stack that is left, and the rest nobody expects back. An interrupt can come at each step: SP is
/// always on one stack or the other, with all that counts above it. The registers that the core put aside when the tasks'
/// interrupt began are on the stack of that time, and it is over only when that one runs again.
#[unsafe(naked)]
unsafe extern "C" fn change(other: *mut *mut u32) {
    naked_asm!(
        "push {{r4-r11, lr}}",
        "vpush {{s16-s31}}",
        "ldr r1, [r0]",
        "mov r2, sp",
        "str r2, [r0]",
        "mov sp, r1",
        "vpop {{s16-s31}}",
        "pop {{r4-r11, pc}}",
    )
}
