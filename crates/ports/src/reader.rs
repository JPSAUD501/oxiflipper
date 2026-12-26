// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};

use crate::Taken;

/// The wires of a reader of doors: D0 on pin 4 and D1 on pin 2, or the contact of a key on pin 17.
pub trait DoorReader {
    /// Listens to both kinds at once. What has the pins makes room only when the person said so.
    fn begin(&mut self, takes_over: bool) -> Result<(), Taken>;

    /// The next code. One of bits is over after a silence, and one of a key comes as long as its reader holds it there.
    fn poll_code(&mut self, cx: &mut Context<'_>) -> Poll<DoorCode>;

    fn rest(&mut self);
}

/// What a reader said.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DoorCode {
    /// The last bit of a card is the lowest. The first byte of a key is the highest.
    pub value: u64,
    pub bits: u8,
    /// It came by the contact.
    pub is_key: bool,
}

/// Listens until it is dropped.
pub struct AtDoor<'p> {
    reader: &'p mut dyn DoorReader,
}

impl<'p> AtDoor<'p> {
    pub fn begin(reader: &'p mut dyn DoorReader, takes_over: bool) -> Result<Self, Taken> {
        reader.begin(takes_over)?;
        Ok(Self { reader })
    }

    pub async fn code(&mut self) -> DoorCode {
        poll_fn(|cx| self.reader.poll_code(cx)).await
    }
}

impl Drop for AtDoor<'_> {
    fn drop(&mut self) {
        self.reader.rest();
    }
}
