// SPDX-License-Identifier: GPL-3.0-only

//! How much a phone may send. Bluetooth has no way to make it wait, so the device says how much room it has, in a
//! characteristic of its own, and the phone counts.

/// The room that a phone has.
pub struct Credit {
    room: u16,
    left: u16,
}

/// The phone sent more than there was room for, so bytes are lost and the connection has to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overrun;

impl Credit {
    /// `room` is what the device can hold. Upstream has 1,024.
    pub const fn new(room: u16) -> Self {
        Self { room, left: room }
    }

    /// The value of the characteristic: the room, with the highest byte first.
    pub fn value(&self) -> [u8; 4] {
        u32::from(self.room).to_be_bytes()
    }

    /// Counts what came.
    pub fn received(&mut self, bytes: usize) -> Result<(), Overrun> {
        self.left = u16::try_from(bytes).ok().and_then(|bytes| self.left.checked_sub(bytes)).ok_or(Overrun)?;
        Ok(())
    }

    /// All that came was read. True when the phone has to be told that it has room again.
    ///
    /// The new value takes the place of what the phone has left, and does not add to it. So it is only told once it used
    /// all of it, or what is still in the air would come on top.
    pub fn emptied(&mut self) -> bool {
        let is_used = self.left == 0;
        if is_used {
            self.left = self.room;
        }
        is_used
    }
}
