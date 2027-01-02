// SPDX-License-Identifier: GPL-3.0-only

use crate::{Frequency, Preset};

/// Where a chip is tuned, and how it listens and sends there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Station<M> {
    pub preset: Preset<M>,
    pub frequency: Frequency,
    /// Without the antenna, so that only a sender right next to it is heard. It is how the frequency analyzer finds the
    /// remote in the person's hand. A module has no such switch, and hears as always.
    pub isolated: bool,
}

impl<M> Station<M> {
    pub const fn new(preset: Preset<M>, frequency: Frequency) -> Self {
        Self { preset, frequency, isolated: false }
    }
}
