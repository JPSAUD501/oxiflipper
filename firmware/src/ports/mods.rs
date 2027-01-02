// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Ref, RefCell, RefMut};

use oxiflipper_ports::mods::Shelf;
use oxiflipper_sandbox::{Asked, Counters, Table};

use crate::{arena::Arena, kept::Kept};

/// Who may ask for the mods on the card at the same time. `platform::app` answers them, one after the other.
pub struct Shelves {
    /// The job of the screen that is on.
    pub front: &'static dyn Shelf,
    /// What an operation without a screen does.
    pub asked: &'static dyn Shelf,
}

struct InArena {
    arena: &'static Arena,
    asked: RefCell<Option<Kept<Asked>>>,
}

impl InArena {
    const fn new(arena: &'static Arena) -> Self {
        Self { arena, asked: RefCell::new(None) }
    }
}

impl Table for InArena {
    fn lay(&self) -> Option<RefMut<'_, Asked>> {
        let mut asked = self.asked.borrow_mut();
        *asked = Kept::beside(self.arena, Asked::empty);
        RefMut::filter_map(asked, |asked| asked.as_deref_mut()).ok()
    }

    fn asked(&self) -> Option<Ref<'_, Asked>> {
        Ref::filter_map(self.asked.borrow(), |asked| asked.as_deref()).ok()
    }

    fn clear(&self) {
        self.asked.take();
    }
}

/// There is one set of them, and only the first call gets it.
#[inline(never)]
pub fn shelves(arena: &'static Arena) -> (Shelves, &'static Counters) {
    let [front, asked] =
        &*defmt::unwrap!(cortex_m::singleton!(: [InArena; 2] = [InArena::new(arena), InArena::new(arena)]));
    let counters: &'static Counters = defmt::unwrap!(cortex_m::singleton!(: Counters = Counters::new(front, asked)));
    (Shelves { front: &counters.front, asked: &counters.asked }, counters)
}
