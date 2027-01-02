// SPDX-License-Identifier: GPL-3.0-only

use core::{
    alloc::Layout,
    ops::{Deref, DerefMut},
    pin::Pin,
    ptr::{self, NonNull},
    sync::atomic::{AtomicPtr, AtomicU8, Ordering::Relaxed},
    task::{Context, Poll},
};

use embassy_time::Timer;

use crate::arena::{Arena, Block};

/// Some work, whatever its size, with all that it keeps in the arena. Its memory is free again when this is dropped.
pub struct Placed<'a, T = ()> {
    work: NonNull<dyn Future<Output = T> + 'a>,
    /// Dropped after the work.
    _block: Block<'a>,
}

impl<'a, T> Placed<'a, T> {
    /// None when there is no room for it. It is inline so that the work is made where it stays, and not on the stack.
    #[allow(dead_code, reason = "a trial can have nothing of that size")]
    #[inline(always)]
    pub fn new<F: Future<Output = T> + 'a>(arena: &'a Arena, make: impl FnOnce() -> F) -> Option<Self> {
        Some(Self::inside(arena.block_beside(Layout::new::<F>())?, make))
    }

    /// The block is one for `F`.
    #[inline(always)]
    fn inside<F: Future<Output = T> + 'a>(block: Block<'a>, make: impl FnOnce() -> F) -> Self {
        let work = block.start().cast::<F>();
        // SAFETY: the block is as large as this and lies as it has to, and is nobody else's.
        unsafe { work.write(make()) };
        Self { work, _block: block }
    }
}

/// Does this in the arena, as soon as there is room for it. It is for what the device does by itself, which nobody waits for
/// and which is large while it goes on: a task would keep the memory for it for as long as the device is on.
#[allow(dead_code, reason = "a trial can have nothing that the device does by itself")]
pub async fn once_there_is_room<T, F: Future<Output = T>>(arena: &Arena, make: impl FnOnce() -> F) -> T {
    /// What takes the room of the arena is open for a while, so nobody has to look often.
    const AGAIN: u64 = 500;
    let block = loop {
        match arena.block_beside(Layout::new::<F>()) {
            Some(block) => break block,
            None => Timer::after_millis(AGAIN).await,
        }
    };
    Placed::inside(block, make).await
}

impl<T> Future for Placed<'_, T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        // SAFETY: `new` wrote it there, only this has it, and it stays in its place until it is dropped.
        unsafe { Pin::new_unchecked(self.work.as_mut()) }.poll(context)
    }
}

impl<T> Drop for Placed<'_, T> {
    fn drop(&mut self) {
        // SAFETY: `new` wrote it there, and nobody uses it after this.
        unsafe { self.work.drop_in_place() };
    }
}

/// A value in the arena, whose memory is free again when this is dropped. It is for what is only there now and then and has
/// an owner that always is.
#[allow(dead_code, reason = "a trial can have nothing that is there only now and then")]
pub struct Boxed<T> {
    value: NonNull<T>,
    /// Dropped after the value.
    _block: Block<'static>,
}

#[allow(dead_code, reason = "a trial can have nothing that is there only now and then")]
impl<T> Boxed<T> {
    /// None when there is no room for it. As above, it is made where it stays.
    #[inline(always)]
    pub fn new(make: impl FnOnce() -> T) -> Option<Self> {
        let block = Arena::shared()?.block_beside(Layout::new::<T>())?;
        let value = block.start().cast::<T>();
        // SAFETY: the block is as large as this and lies as it has to, and is nobody else's.
        unsafe { value.write(make()) };
        Some(Self { value, _block: block })
    }
}

impl<T> Deref for Boxed<T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: `new` wrote it there, and it stays until this is dropped.
        unsafe { self.value.as_ref() }
    }
}

impl<T> DerefMut for Boxed<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as above, and nobody else has it.
        unsafe { self.value.as_mut() }
    }
}

impl<T> Drop for Boxed<T> {
    fn drop(&mut self) {
        // SAFETY: `new` wrote it there, and nobody uses it after this.
        unsafe { self.value.drop_in_place() };
    }
}

/// What an interrupt writes and a job reads. It is in the arena, and only for as long as somebody has a [`Share`] of it.
/// Tasks take turns, so only what an interrupt does can come in between.
pub struct Spot<T> {
    /// Nothing while nobody has a share, or somebody is at it.
    value: AtomicPtr<Kept<T>>,
    shares: AtomicU8,
}

#[allow(dead_code, reason = "as below")]
struct Kept<T> {
    value: T,
    block: Block<'static>,
}

#[allow(dead_code, reason = "a trial can have no interrupt that writes anything")]
impl<T: Send> Spot<T> {
    pub const fn new() -> Self {
        Self { value: AtomicPtr::new(ptr::null_mut()), shares: AtomicU8::new(0) }
    }

    /// The first who shares it makes it. None when there is no room for it.
    #[inline(always)]
    pub fn share(&'static self, make: impl FnOnce() -> T) -> Option<Share<T>> {
        let shares = self.shares.load(Relaxed);
        if shares == 0 {
            let block = Arena::shared()?.block_beside(Layout::new::<Kept<T>>())?;
            let value = block.start().cast::<Kept<T>>();
            // SAFETY: the block is as large as this and lies as it has to, and nobody else has it.
            unsafe { value.write(Kept { value: make(), block }) };
            self.value.store(value.as_ptr(), Relaxed);
        }
        self.shares.store(shares + 1, Relaxed);
        Some(Share(self))
    }

    /// None while nobody has a share.
    pub fn with<R>(&self, act: impl FnOnce(&mut T) -> R) -> Option<R> {
        cortex_m::interrupt::free(|_| {
            let value = self.value.load(Relaxed);
            // Nobody gets it twice.
            self.value.store(ptr::null_mut(), Relaxed);
            // SAFETY: it stays until the last share is gone, which cannot be now.
            let done = unsafe { value.as_mut() }.map(|kept| act(&mut kept.value));
            self.value.store(value, Relaxed);
            done
        })
    }

    /// The same for an interrupt that has to be quick and lets others come between.
    ///
    /// # Safety
    /// No interrupt that uses it is more urgent than the one that calls this.
    pub unsafe fn get(&self, act: impl FnOnce(&mut T)) {
        // SAFETY: as above, and a task only reaches it while no interrupt comes.
        if let Some(kept) = unsafe { self.value.load(Relaxed).as_mut() } {
            act(&mut kept.value);
        }
    }
}

#[allow(dead_code, reason = "as above")]
pub struct Share<T: 'static>(&'static Spot<T>);

impl<T> Drop for Share<T> {
    fn drop(&mut self) {
        let Spot { value, shares } = self.0;
        let left = shares.load(Relaxed) - 1;
        shares.store(left, Relaxed);
        if left != 0 {
            return;
        }
        let kept = value.load(Relaxed);
        // An interrupt is over before this goes on, so it comes before or finds nothing.
        value.store(ptr::null_mut(), Relaxed);
        // SAFETY: nobody else can reach it any more, and its block is given back after it, once.
        unsafe {
            let block = ptr::read(&raw const (*kept).block);
            ptr::drop_in_place(&raw mut (*kept).value);
            drop(block);
        }
    }
}
