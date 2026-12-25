// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use oxiflipper_ports::{self as ports, SerialPins};

/// A GPS module that says what a test tells it to, at one speed. At any other nobody understands it.
#[derive(Clone, Default)]
pub struct Gps(Rc<RefCell<Module>>);

#[derive(Default)]
struct Module {
    speed: u32,
    heard_at: Option<u32>,
    came: VecDeque<u8>,
}

impl Gps {
    /// How fast it speaks from now on.
    pub fn set_speed(&self, speed: u32) {
        self.0.borrow_mut().speed = speed;
    }

    /// It says this. Nobody hears it unless somebody listens.
    pub fn say(&self, text: &str) {
        let mut module = self.0.borrow_mut();
        let Some(speed) = module.heard_at else { return };
        let is_understood = speed == module.speed;
        module.came.extend(text.bytes().map(|byte| if is_understood { byte } else { !byte }));
    }

    pub fn is_heard(&self) -> bool {
        self.0.borrow().heard_at.is_some()
    }
}

impl ports::Gps for Gps {
    fn listen(&mut self, _: SerialPins, speed: u32) {
        let mut module = self.0.borrow_mut();
        module.heard_at = Some(speed);
        module.came.clear();
    }

    fn read(&mut self, into: &mut [u8]) -> usize {
        let mut module = self.0.borrow_mut();
        let count = module.came.len().min(into.len());
        for (place, byte) in into.iter_mut().zip(module.came.drain(..count)) {
            *place = byte;
        }
        count
    }

    fn rest(&mut self) {
        let mut module = self.0.borrow_mut();
        module.heard_at = None;
        module.came.clear();
    }
}
