// SPDX-License-Identifier: GPL-3.0-only

//! What only some apps need, or the list of them only now and then. It is behind this one name, so that a firmware can have
//! the code for it somewhere else than in the flash.

use core::{alloc::Layout, convert::Infallible, future::pending};

use oxiflipper_ports::mods::Trouble;
use oxiflipper_sandbox::{Done, Job, Opening, Placed, Window};

use crate::{arena::Arena, errand::Worker, stand::Stack};

/// What an errand with the mods needs of a stack, in words. It is too much for the stack of all others, and can take
/// seconds. `cargo budget --stack` says how deep it gets, without what is called through a pointer.
const SIZE: usize = 8 * 1024 / 4;

pub struct Seldom {
    pub arena: &'static Arena,
}

impl Seldom {
    /// What an app has of the radios, the readers, the cable and the pins, for as long as it is open. That is nothing yet.
    /// It is polled before the app runs.
    pub async fn serve(&self, _name: &str, _window: &Window) -> Infallible {
        pending().await
    }

    /// Puts an app in its memory, which begins at `base`.
    pub async fn load(&self, opening: &Opening<'_>, into: &mut [u8], base: u32) -> Option<Result<Placed, Trouble>> {
        Some(opening.load(&Worker, into, base).await)
    }

    pub async fn errand(&self, job: Job<'_>) -> Option<Result<Done, Trouble>> {
        let mut block = self.arena.block(Layout::new::<Stack<SIZE>>())?;
        Some(Stack::<SIZE>::place(block.bytes())?.run(|here| job.perform(here)).await)
    }
}
