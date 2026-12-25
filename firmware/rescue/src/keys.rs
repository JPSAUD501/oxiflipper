// SPDX-License-Identifier: GPL-3.0-only

use stm32_metapac::gpio::vals::Pupdr;

use crate::{
    clock::wait,
    pins::{self, BACK, LEFT, OK},
};

/// Which keys are down, of those that something here asks about.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Keys {
    pub left: bool,
    pub ok: bool,
    pub back: bool,
}

impl Keys {
    pub fn listen() {
        pins::wake();
        LEFT.listen(Pupdr::PullUp);
        OK.listen(Pupdr::PullDown);
        BACK.listen(Pupdr::PullUp);
        // Assumed: the wires follow in less than this. Upstream waits for 100 ms.
        wait(20_000);
    }

    pub fn read() -> Self {
        Self { left: !LEFT.is_high(), ok: OK.is_high(), back: !BACK.is_high() }
    }
}
