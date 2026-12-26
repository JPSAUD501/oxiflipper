// SPDX-License-Identifier: GPL-3.0-only

/// A value that is to be kept. It is read in parts while it is written, and others have their turn in between.
pub trait Bytes {
    /// It is the same for as long as nothing is [`Changed`].
    fn length(&self) -> usize;

    /// From this byte on, all of them. Nobody asks for more than there are.
    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Changed>;
}

/// There is another value in its place by now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Changed;

impl Bytes for &[u8] {
    fn length(&self) -> usize {
        self.len()
    }

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Changed> {
        into.copy_from_slice(self.get(from..from + into.len()).ok_or(Changed)?);
        Ok(())
    }
}
