// SPDX-License-Identifier: GPL-3.0-only

//! What a part knows of the firmware that loaded it: what to do with a panic, and who runs plain code on a stack.

#![allow(unsafe_code)]

use core::{cell::Cell, hint, mem::MaybeUninit};

use oxiflipper_ports::{Errands, Here, Stand, Stop};

use crate::Begun;

/// It finds on the stack where the panic was.
pub type Panicked = fn() -> !;

/// The firmware has the code that goes from one stack to another, so no part brings it.
pub trait Stacks {
    /// Puts this on a stack in the memory. It goes on there each time that what this gives is polled, and comes to its end at
    /// once when that is dropped, with nothing left to wait for.
    fn begin<'s>(&self, memory: &'s mut [MaybeUninit<u32>], work: &'s mut dyn FnMut(&dyn Here)) -> Begun<'s, ()>;
}

/// The firmware fills it in before any code of the part runs.
pub(crate) struct Known {
    panicked: Cell<Panicked>,
    stacks: Cell<Option<&'static dyn Stacks>>,
}

pub(crate) static KNOWN: Known = Known { panicked: Cell::new(nobody), stacks: Cell::new(None) };

// SAFETY: all our tasks run in one interrupt, and a part is only used from there.
unsafe impl Sync for Known {}

impl Known {
    pub(crate) fn meet(&self, panicked: Panicked, stacks: &'static dyn Stacks) {
        self.panicked.set(panicked);
        self.stacks.set(Some(stacks));
    }
}

fn nobody() -> ! {
    loop {
        hint::spin_loop();
    }
}

/// Whoever reads the `PanicInfo` brings the path of every file with a panic into the part.
#[cfg(feature = "code")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    KNOWN.panicked.get()()
}

/// A stack of so many words for plain code of a part. It lies in the memory of the work, so it is for what the one stack of
/// the firmware is not: what takes long, or waits for somebody. About 1,200 bytes of it are for interrupts.
pub struct OwnStack<const WORDS: usize>;

impl<const WORDS: usize> Errands for OwnStack<WORDS> {
    async fn run<T>(&self, stop: &Stop, work: impl FnOnce(Stand<'_>) -> T) -> T {
        let mut memory = [const { MaybeUninit::uninit() }; WORDS];
        let (mut work, mut done) = (Some(work), None);
        if let Some(stacks) = KNOWN.stacks.get() {
            stacks.begin(&mut memory, &mut |here| done = work.take().map(|work| work(Stand::new(here, stop)))).await;
        }
        done.unwrap_or_else(|| unreachable!("the firmware was there before any of this ran"))
    }
}
