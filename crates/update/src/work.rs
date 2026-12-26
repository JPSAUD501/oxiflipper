// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_archive::{Damaged, Memory, Unpacker};
use oxiflipper_rescue::PAGE;

/// The memory that an update needs, about 50 KB. There is one, and it is made to live in a `static`. All of it is zeros
/// before it is used, so the updater does not have to bring it along.
pub struct Workspace {
    pub(crate) memory: Memory,
    pub(crate) input: [u8; INPUT],
    pub(crate) page: [u8; PAGE],
}

const INPUT: usize = 4096;

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub const fn new() -> Self {
        Self { memory: Memory::new(), input: [0; INPUT], page: [0; PAGE] }
    }

    /// The next bytes that an archive has for these.
    pub fn unpack<'w>(&'w mut self, unpacker: &mut Unpacker, input: &mut &[u8]) -> Result<&'w [u8], Damaged> {
        unpacker.next(input, &mut self.memory)
    }

    /// Without this it is done when the first archive comes, and takes 10 KB of the stack while there is less left.
    pub fn prepare(&mut self) {
        self.memory.prepare();
    }
}
