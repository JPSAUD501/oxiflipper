// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_archive::{Damaged, Unpacker, WINDOW};
use oxiflipper_rescue::PAGE;

/// The memory to unpack an archive, about 34 KB. It is zeros before it is used, so no program has to bring it along.
/// There is one, and it is made to live in a `static`.
pub struct Workspace {
    /// What was unpacked last. Between two archives it is a [`Desk`].
    window: [[u8; PAGE]; WINDOW / PAGE],
    input: [u8; INPUT],
}

/// The memory to read, check and copy whatever is not packed.
pub struct Desk<'r> {
    pub(crate) input: &'r mut [u8; PAGE],
    pub(crate) page: &'r mut [u8; PAGE],
}

impl<'r> Desk<'r> {
    pub const ROOM: [[u8; PAGE]; 2] = [[0; PAGE]; 2];

    pub const fn new([input, page]: &'r mut [[u8; PAGE]; 2]) -> Self {
        Self { input, page }
    }
}

const INPUT: usize = 2048;

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub const fn new() -> Self {
        Self { window: [[0; PAGE]; WINDOW / PAGE], input: [0; INPUT] }
    }

    /// The next bytes that an archive has for these.
    pub fn unpack<'w>(&'w mut self, unpacker: &mut Unpacker, input: &mut &[u8]) -> Result<&'w [u8], Damaged> {
        unpacker.next(input, self.window.as_flattened_mut())
    }

    /// As [`Workspace::unpack`], for whoever takes a part of it now and the rest later. This says where the bytes are in
    /// [`Workspace::window`], and they stay there until the next call.
    pub fn unpack_part(&mut self, unpacker: &mut Unpacker, input: &mut &[u8]) -> Result<Range<usize>, Damaged> {
        unpacker.step(input, self.window.as_flattened_mut())
    }

    pub fn window(&self) -> &[u8] {
        self.window.as_flattened()
    }

    pub(crate) fn parts(&mut self) -> (&mut [u8; INPUT], &mut [u8]) {
        (&mut self.input, self.window.as_flattened_mut())
    }

    /// For what comes before an archive is unpacked, or after it.
    pub const fn desk(&mut self) -> Desk<'_> {
        let [input, page, ..] = &mut self.window;
        Desk { input, page }
    }
}
