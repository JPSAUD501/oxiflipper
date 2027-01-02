// SPDX-License-Identifier: GPL-3.0-only

//! A stack for plain code that waits where it stands: see [`Here`].
//!
//! It is a block of memory that whoever runs the code has for it. Where the code waits, the task goes back to the executor,
//! and the others run. The next time that the task is polled, the code goes on.

use core::{
    arch::naked_asm,
    cell::{Cell, UnsafeCell},
    pin::Pin,
    ptr::{NonNull, null_mut},
    task::{Context, Poll, Waker},
};

use cortex_m::{asm, peripheral::MPU};
use oxiflipper_ports::{Ask, Card, Here, Missed, Stand, Stop, Stopped, ask};
use oxiflipper_storage::File;

/// What was never used still has this in it.
const PAINT: u32 = 0xcccc_cccc;

/// So many words, and right below them some bytes that nobody may touch. The chip itself stops code that goes too deep.
#[repr(C, align(32))]
pub struct Stack<const WORDS: usize> {
    guard: [u32; 8],
    words: UnsafeCell<[u32; WORDS]>,
}

impl<const WORDS: usize> Stack<WORDS> {
    pub const fn new() -> Self {
        const { assert!(WORDS.is_multiple_of(8), "a stack ends at a multiple of eight bytes") };
        Self { guard: [PAINT; 8], words: UnsafeCell::new([PAINT; WORDS]) }
    }

    /// Makes one in memory that somebody else has. One that is made elsewhere first would take as much of the stack that runs.
    pub fn place(memory: &mut [u8]) -> Option<&mut Self> {
        // SAFETY: a stack is only words, and any bytes are some. All of them are written here anyway.
        let stack = unsafe { memory.align_to_mut::<Self>() }.1.first_mut()?;
        stack.guard.fill(PAINT);
        stack.words.get_mut().fill(PAINT);
        Some(stack)
    }

    /// How many bytes of it were never used.
    #[allow(dead_code, reason = "only a trial asks")]
    pub fn left(&mut self) -> usize {
        self.words.get_mut().iter().take_while(|word| **word == PAINT).count() * size_of::<u32>()
    }

    /// Runs this on it. When what this gives is dropped before the end, the work goes on at once, and all that it waits for
    /// from then on is [`Stopped`], so that it cleans up behind it.
    pub async fn run<T>(&mut self, work: impl FnOnce(&dyn Here) -> T) -> T {
        let (mut work, mut done) = (Some(work), None);
        let mut does = |here: &dyn Here| done = work.take().map(|work| work(here));
        let mut does: Work<'_> = &mut does;
        let place = Place {
            other: Cell::new(null_mut()),
            work: NonNull::from(&mut does).cast(),
            is_done: Cell::new(false),
            waker: Cell::new(None),
        };
        let guard = (&raw const self.guard).addr() as u32;
        // SAFETY: the words are this block's own, and nothing is on them, because `self` is borrowed for the whole ride.
        place.other.set(unsafe { begin(self.words.get().cast::<u32>().add(WORDS), &place) });
        Ride { place: &place, guard, is_on: true }.await;
        defmt::unwrap!(done)
    }
}

type Work<'w> = &'w mut dyn FnMut(&dyn Here);

/// What both sides know of a ride.
struct Place {
    /// Where the stack was left that does not run now: the one of the work, or the one of the tasks.
    other: Cell<*mut u32>,
    work: NonNull<Work<'static>>,
    is_done: Cell<bool>,
    /// Of the task that waits for the work. There is none when that one went away.
    waker: Cell<Option<NonNull<Waker>>>,
}

impl Here for Place {
    fn stand(&self, poll: &mut dyn FnMut(&mut Context<'_>) -> Poll<()>) -> Result<(), Stopped> {
        loop {
            // Not from one round to the next: each turn of the task can bring another.
            let waker = self.waker.get().ok_or(Stopped)?;
            // SAFETY: `go` has it until this changes back, and it is not used after that.
            let waker = unsafe { waker.as_ref() };
            if poll(&mut Context::from_waker(waker)).is_ready() {
                return Ok(());
            }
            // SAFETY: only the work has this, so its stack is the one that runs, and the other one waits in `go`.
            unsafe { change(self.other.as_ptr()) };
        }
    }

    fn ask(&self, stop: &Stop, card: &dyn Card, asked: &mut Ask<'_>, opened: Option<&mut File>) -> Result<(), Missed> {
        ask(Stand::new(self, stop), card, asked, opened)
    }
}

/// The work on its way. It is on its stack only while this is there: it borrows from whoever has this.
struct Ride<'r> {
    place: &'r Place,
    guard: u32,
    is_on: bool,
}

impl Ride<'_> {
    /// Goes on with it until it waits or is done, which this says.
    fn go(&mut self, waker: Option<&Waker>) -> bool {
        self.place.waker.set(waker.map(NonNull::from));
        let before = guard(Region { base: self.guard, attributes: NOTHING });
        // SAFETY: the other stack is one that `begin` made or that `stand` left, and it is still as it was then. All that the
        // work borrows is there, because it is over before this is dropped.
        unsafe { change(self.place.other.as_ptr()) };
        guard(before);
        self.place.waker.set(None);
        self.is_on = !self.place.is_done.get();
        !self.is_on
    }
}

impl Future for Ride<'_> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.go(Some(cx.waker())) { Poll::Ready(()) } else { Poll::Pending }
    }
}

impl Drop for Ride<'_> {
    fn drop(&mut self) {
        while self.is_on && !self.go(None) {}
    }
}

struct Region {
    base: u32,
    attributes: u32,
}

/// 32 bytes that are there for nobody, and hold no code.
const NOTHING: u32 = 1 << 28 | 4 << 1 | 1;

/// Puts this in the place of what the last region of an app says, and gives that. An app only runs while no task does, so
/// it never sees this one.
fn guard(region: Region) -> Region {
    const NUMBER: u32 = 5;
    const VALID: u32 = 1 << 4;
    asm::dmb();
    // SAFETY: what is taken is the end of a stack, which nobody uses who does not go too deep, and it is given back before
    // the stack is anything else. The regions are only written in tasks, and no task runs over another.
    let before = unsafe {
        let mpu = &*MPU::PTR;
        mpu.rnr.write(NUMBER);
        let before = Region { base: mpu.rbar.read(), attributes: mpu.rasr.read() };
        mpu.rasr.write(0);
        mpu.rbar.write(region.base & !0x1f | VALID | NUMBER);
        mpu.rasr.write(region.attributes);
        before
    };
    asm::dsb();
    asm::isb();
    before
}

/// Makes a stack as if [`enter`] had called [`change`] at its start, and says where it was left then.
///
/// # Safety
///
/// `top` is the end of a stack where nothing is, and a multiple of eight.
unsafe fn begin(top: *mut u32, place: &Place) -> *mut u32 {
    /// What `change` takes from a stack: sixteen floats, eight registers and where it goes on.
    const FRAME: usize = 16 + 8 + 1;
    // SAFETY: all of it is inside of the stack.
    unsafe {
        let frame = top.sub(FRAME);
        frame.add(16).write_volatile((&raw const *place).addr() as u32);
        frame.add(FRAME - 1).write_volatile(enter as unsafe extern "C" fn() as usize as u32);
        frame
    }
}

/// R4 is the first register that `change` gives back.
#[unsafe(naked)]
unsafe extern "C" fn enter() {
    naked_asm!("mov r0, r4", "b {work}", work = sym work)
}

extern "C" fn work(place: &Place) -> ! {
    // SAFETY: it is there until the ride is over, and nobody else uses it.
    unsafe { (*place.work.as_ptr())(place) };
    place.is_done.set(true);
    loop {
        // SAFETY: the other stack waits in `go`, and nobody comes back here.
        unsafe { change(place.other.as_ptr()) };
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
/// always on one stack or the other, with all that counts above it.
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
