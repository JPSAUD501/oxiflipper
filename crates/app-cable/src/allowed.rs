// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Ban, Nature, Refusal, Right, Rights};

/// Whether the app that is open may have something typed at this moment.
#[derive(Clone, Copy, Debug)]
pub struct Allowed {
    named: Rights,
    given: Rights,
    has_key: bool,
    is_locked: bool,
}

impl Allowed {
    /// The rights that the app says that it needs, and those that the person gave.
    pub const fn new(named: Rights, given: Rights) -> Self {
        Self { named, given, has_key: false, is_locked: false }
    }

    /// Before the app hears of anything: whether that is a key whose action `sends` on the picture.
    pub const fn set_key(&mut self, sends: bool) {
        self.has_key = sends;
    }

    pub const fn set_locked(&mut self, is_locked: bool) {
        self.is_locked = is_locked;
    }

    /// To type takes both, the right and a key. For the rest that sends, the key is what counts.
    pub fn check(&self, right: Right, nature: Nature) -> Result<(), Refusal> {
        let is_let = self.given.has(right) || nature == Nature::Sends && right != Right::Keyboard;
        let ban = if !(self.named.has(right) && is_let) {
            Ban::Right(right)
        } else if self.is_locked {
            Ban::Locked
        } else if nature.needs_key() && !self.has_key {
            Ban::Key
        } else {
            return Ok(());
        };
        Err(Refusal::NotAllowed(ban))
    }
}
