// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_stays::Stays;

use crate::Taken;

/// The wires of a reader of doors: D0 on pin 4 and D1 on pin 2, or the contact of a key on pin 17.
pub trait DoorReader {
    /// Listens to both kinds at once. What has the pins makes room only when the person said so.
    fn begin(&mut self, takes_over: bool) -> Result<(), Taken>;

    /// What comes next. A code of bits is over after a silence, and one of a key comes as long as its reader holds it there.
    fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<DoorNews>;

    fn rest(&mut self);
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DoorNews {
    Code(DoorCode),
    /// Something came, and it is no code. What a bad contact says again and again is told once.
    Unread(Unread),
    /// Something else has the pins now. It listens again by itself once they are free.
    Taken(Taken),
}

/// Why what came is no code.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Unread {
    /// Bits are missing, or there are more than any code has.
    Bits,
    /// It came whole, and no card and no keypad has this many bits. One is often missing at an end.
    Length(u8),
    /// The check of a key is wrong, as when it does not touch well.
    Check,
    /// Two cards or two keys at once.
    Several,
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

    pub async fn news(&mut self) -> DoorNews {
        poll_fn(|cx| self.reader.poll_news(cx)).await
    }
}

impl Drop for AtDoor<'_> {
    fn drop(&mut self) {
        self.reader.rest();
    }
}
