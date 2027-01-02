// SPDX-License-Identifier: GPL-3.0-only

//! A stack for plain code that waits where it stands: see [`Here`].
//!
//! It is a block of memory that whoever runs the code has for it. Where the code waits, the task goes back to the executor,
//! and the others run. The next time that the task is polled, the code goes on.

use core::{
    arch::naked_asm,
    cell::{Cell, UnsafeCell},
    marker::PhantomPinned,
    mem::MaybeUninit,
    ops::Range,
    pin::Pin,
    ptr::NonNull,
    slice,
    task::{Context, Poll, Waker},
};

use cortex_m::{asm, peripheral::MPU};
use oxiflipper_firmware_modules::{Begun, Stacks};
use oxiflipper_ports::{Ask, Card, Errands, Here, Missed, Stand, Stop, Stopped, ask};
use oxiflipper_storage::File;

/// What was never used still has this in it.
const PAINT: u32 = 0xcccc_cccc;
/// So many words that nobody may touch, which are as much as the chip can guard at least.
const GUARD: usize = 8;

/// So many words, and right below them some bytes that nobody may touch. The chip stops code that touches them.
/// A large function can step over them, so `cargo budget` says whether a stack is large enough.
#[repr(C, align(32))]
pub struct Stack<const WORDS: usize> {
    guard: [u32; GUARD],
    words: UnsafeCell<[u32; WORDS]>,
}

impl<const WORDS: usize> Stack<WORDS> {
    #[allow(dead_code, reason = "most are made in memory that is there")]
    pub const fn new() -> Self {
        const { assert!(WORDS.is_multiple_of(8), "a stack ends at a multiple of eight bytes") };
        Self { guard: [PAINT; GUARD], words: UnsafeCell::new([PAINT; WORDS]) }
    }

    /// Makes one in memory that somebody else has. One that is made elsewhere first would take as much of the stack that runs.
    #[allow(dead_code, reason = "only a script has one in a block of the arena")]
    pub fn place(memory: &mut [u8]) -> Option<&mut Self> {
        // SAFETY: a stack is only words, and any bytes are some. All of them are written here anyway.
        let stack = unsafe { memory.align_to_mut::<MaybeUninit<Self>>() }.1.first_mut()?;
        Some(Self::paint(stack))
    }

    /// The same in a place that is only for it.
    #[inline(never)]
    pub fn paint(place: &mut MaybeUninit<Self>) -> &mut Self {
        // SAFETY: it is only words, and after this each of them is one.
        unsafe {
            slice::from_raw_parts_mut(place.as_mut_ptr().cast(), size_of::<Self>() / 4).fill(MaybeUninit::new(PAINT));
            place.assume_init_mut()
        }
    }

    /// How many bytes of it were never used.
    #[allow(dead_code, reason = "only a trial asks")]
    pub fn left(&mut self) -> usize {
        self.words.get_mut().iter().take_while(|word| **word == PAINT).count() * size_of::<u32>()
    }

    /// Runs this on it. When what this gives is dropped before the end, the work goes on at once, and all that it waits for
    /// from then on is [`Stopped`], so that it cleans up behind it.
    #[allow(dead_code, reason = "only a script has a stack of its own")]
    pub async fn run<T>(&mut self, work: impl FnOnce(&dyn Here) -> T) -> T {
        let (mut work, mut done) = (Some(work), None);
        self.ride(&mut |here| done = work.take().map(|work| work(here))).await;
        defmt::unwrap!(done)
    }

    /// The same for work that says by itself what came of it. All that has a stack goes through this one.
    pub fn ride<'r>(&'r mut self, work: Work<'r>) -> Ride<'r> {
        let place = (&raw mut *self).cast::<MaybeUninit<u32>>();
        // SAFETY: all of it is words, and it is this block's own.
        Ride::on(unsafe { slice::from_raw_parts_mut(place, size_of::<Self>() / 4) }, work)
    }
}

/// A stack that is there for as long as the work on it, in the memory of whoever waits for that.
#[allow(dead_code, reason = "most work is short, and has the stack of `errand`")]
pub struct Own<const WORDS: usize>;

impl<const WORDS: usize> Errands for Own<WORDS> {
    async fn run<T>(&self, stop: &Stop, work: impl FnOnce(Stand<'_>) -> T) -> T {
        // As words it has no alignment of its own, which the memory of a piece could not give.
        let mut memory = [const { MaybeUninit::uninit() }; WORDS];
        let (mut work, mut done) = (Some(work), None);
        Stacked.begin(&mut memory, &mut |here| done = work.take().map(|work| work(Stand::new(here, stop)))).await;
        defmt::unwrap!(done)
    }
}

type Work<'w> = &'w mut dyn FnMut(&dyn Here);

/// Work on a stack, which is nobody else's for as long as this is there. Both sides know this of it.
pub struct Ride<'r> {
    guard: u32,
    /// Where the stack was left that does not run now: the one of the work, or the one of the tasks.
    other: Cell<*mut u32>,
    turn: Cell<Turn>,
    work: UnsafeCell<Work<'r>>,
    /// Of the task that waits for the work. There is none when that one went away.
    waker: Cell<Option<NonNull<Waker>>>,
    /// The work has the address of this.
    _stack: PhantomPinned,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// Nothing is on the stack yet.
    First,
    Next,
    Over,
}

impl Here for Ride<'_> {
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

impl<'r> Ride<'r> {
    /// The memory starts with the guard, at a multiple of 32, and its end is one of eight.
    fn on(memory: &'r mut [MaybeUninit<u32>], work: Work<'r>) -> Self {
        let Range { start, end } = memory.as_mut_ptr_range();
        Self {
            guard: start.addr() as u32,
            other: Cell::new(end.cast()),
            turn: Cell::new(Turn::First),
            work: UnsafeCell::new(work),
            waker: Cell::new(None),
            _stack: PhantomPinned,
        }
    }

    /// Goes on with it until it waits or is done, which this says.
    fn go(&self, waker: Option<&Waker>) -> bool {
        self.waker.set(waker.map(NonNull::from));
        let before = guard(Region { base: self.guard, attributes: NOTHING });
        // SAFETY: the other stack is one that `begin` made or that `stand` left, and it is still as it was then. All that the
        // work borrows is there, because it is over before this is dropped.
        unsafe { change(self.other.as_ptr()) };
        guard(before);
        self.waker.set(None);
        self.turn.get() == Turn::Over
    }
}

impl Future for Ride<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let this = self.into_ref().get_ref();
        if this.turn.get() == Turn::First {
            this.turn.set(Turn::Next);
            // SAFETY: nothing is on the stack, and it ends at a multiple of eight. This does not move any more.
            this.other.set(unsafe { begin(this.other.get(), this) });
        }
        if this.go(Some(cx.waker())) { Poll::Ready(()) } else { Poll::Pending }
    }
}

impl Drop for Ride<'_> {
    fn drop(&mut self) {
        while self.turn.get() == Turn::Next && !self.go(None) {}
    }
}

/// [`Stacks`] for the parts.
#[allow(dead_code, reason = "a trial can be without parts")]
pub struct Stacked;

impl Stacks for Stacked {
    fn begin<'s>(&self, memory: &'s mut [MaybeUninit<u32>], work: Work<'s>) -> Begun<'s, ()> {
        let (place, rest) = memory.split_at_mut(size_of::<Ride<'_>>().div_ceil(size_of::<u32>()));
        let (from, whole) = (rest.as_ptr().align_offset(size_of_val(&[0_u32; GUARD])), rest.len());
        let memory = &mut rest[from..from + (whole - from) / 2 * 2];
        memory.fill(MaybeUninit::new(PAINT));
        const { assert!(align_of::<Ride<'_>>() <= align_of::<u32>(), "it lies where words do") };
        let place = NonNull::from(place).cast::<Ride<'s>>();
        // SAFETY: there is room for it, which is nobody else's for as long as what this gives.
        unsafe {
            place.write(Ride::on(memory, work));
            Begun::new(place)
        }
    }
}

struct Region {
    base: u32,
    attributes: u32,
}

/// 32 bytes that are there for nobody, and hold no code.
const NOTHING: u32 = 1 << 28 | 4 << 1 | 1;

/// Puts this in the place of what the first region of an app says, and gives that. An app only runs while no task does, so
/// it never sees this one. The first one is of its code: without it a task can also write there, and without one of its data
/// it could not write where that [lies over the code](oxiflipper_sandbox::Placed).
fn guard(region: Region) -> Region {
    const NUMBER: u32 = 0;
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
unsafe fn begin(top: *mut u32, place: &Ride<'_>) -> *mut u32 {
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

extern "C" fn work(ride: &Ride<'_>) -> ! {
    // SAFETY: it is there until the ride is over, and nobody else uses it.
    unsafe { (*ride.work.get())(ride) };
    ride.turn.set(Turn::Over);
    loop {
        // SAFETY: the other stack waits in `go`, and nobody comes back here.
        unsafe { change(ride.other.as_ptr()) };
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
