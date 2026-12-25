// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{Deref, DerefMut};

use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use oxiflipper_turns::{Rest, Turn, Turns};

type Shared = Turns<NoopRawMutex, Part>;

pub fn call() {
    keep![
        Shared::new,
        Shared::try_take,
        take,
        Turn::<NoopRawMutex, Part>::deref,
        Turn::<NoopRawMutex, Part>::deref_mut
    ];
    keep![drop::<Turn<'_, NoopRawMutex, Part>>];
}

fn take(shared: &Shared) {
    crate::future(shared.take());
}

struct Part;

impl Rest for Part {
    fn rest(&mut self) {
        core::hint::black_box(self);
    }
}
