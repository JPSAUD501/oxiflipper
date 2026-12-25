// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;
use std::rc::Rc;

use oxiflipper_ports::{self as ports, Identity, Permit, Restart};

/// A Flipper Zero with all of its flash free for a firmware. It only notes that it should start again.
#[derive(Clone)]
pub struct Machine(Rc<Inside>);

struct Inside {
    radio: Cell<Option<[u8; 6]>>,
    asked: Cell<Option<Restart>>,
}

impl Machine {
    pub(crate) fn new() -> Self {
        Self(Rc::new(Inside { radio: Cell::new(Some([1, 20, 0, 0, 0, 3])), asked: Cell::new(None) }))
    }

    pub fn set_radio(&self, radio: Option<[u8; 6]>) {
        self.0.radio.set(radio);
    }

    /// What it was asked to start since the last time.
    pub fn restarted(&self) -> Option<Restart> {
        self.0.asked.take()
    }
}

impl ports::Machine for Machine {
    fn identity(&self) -> Identity {
        Identity { target: 7, end: 215, options: [0; 128] }
    }

    fn radio(&self) -> Option<[u8; 6]> {
        self.0.radio.get()
    }

    fn restart(&self, into: Restart, _: &dyn Permit) {
        self.0.asked.set(Some(into));
    }
}
