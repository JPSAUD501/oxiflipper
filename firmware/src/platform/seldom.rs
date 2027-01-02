// SPDX-License-Identifier: GPL-3.0-only

//! What only some apps need, or the list of them only now and then. It is behind this one name, so that a firmware can have
//! the code for it somewhere else than in the flash.

use core::{alloc::Layout, convert::Infallible, future::pending};

use oxiflipper_ports::{Here, mods::Trouble};
use oxiflipper_sandbox::{Done, Errand, Listing, Window};

use crate::{arena::Arena, stand::Stack};

/// What an errand with the mods needs of a stack, in words. It is too much for the stack of all others, and can take
/// seconds.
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

    async fn stand<T>(&self, work: impl FnOnce(&dyn Here) -> T) -> Option<T> {
        let mut block = self.arena.block(Layout::new::<Stack<SIZE>>())?;
        Some(Stack::<SIZE>::place(block.bytes())?.run(work).await)
    }

    pub async fn list(&self, listing: Listing<'_>) -> Option<Result<u16, Trouble>> {
        self.stand(|here| listing.make(here)).await
    }

    pub async fn errand(&self, errand: Errand<'_>) -> Option<Result<Done, Trouble>> {
        self.stand(|here| errand.perform(here)).await
    }
}
