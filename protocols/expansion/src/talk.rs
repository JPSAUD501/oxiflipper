// SPDX-License-Identifier: GPL-3.0-only

use crate::SILENCE;
use crate::frame::{Data, MOST};

/// What a [`Host`](crate::Host) has for the sessions of its module: a [`Talk`], or [nothing](NoSession).
pub trait Sessions {
    const ARE_POSSIBLE: bool = false;

    fn clear(&mut self) {}

    /// The session is over. A status that was on its way to the last frame can still come.
    fn close(&mut self) {}

    /// Takes a frame, unless a status [is owed](Self::is_owed): then it is not its turn. True when it gets its status now.
    fn hear(&mut self, _: &Data) -> bool {
        true
    }

    fn is_owed(&self) -> bool {
        false
    }

    fn next(&mut self, _now: u64) -> Option<Data> {
        None
    }

    fn confirm(&mut self) {}

    fn is_confirmed(&self) -> bool {
        true
    }

    /// A frame that nobody confirmed is only missed when there is more to say, as Momentum has it: a module confirms what it
    /// read, and it may read when it has the time.
    fn gives_up_at(&self) -> Option<u64> {
        None
    }
}

/// Nobody answers what a module says in a session, so none opens, and the module is told so.
pub struct NoSession;

impl Sessions for NoSession {}

/// How much of what came can wait for the session. It can be busy for longer than the quarter of a second that a module waits
/// for its status, such as with a slow card. This keeps what a person does with a module meanwhile: one press of a key is
/// about 30 bytes. Whoever sends a file has to wait for the card anyway.
const KEPT: usize = 4 * MOST;

/// What goes through a session, both ways, one frame at a time.
///
/// The two ways never wait for each other. A session may take nothing more before it could say what it has to say, so that
/// goes on while the other side waits for a status.
pub struct Talk {
    /// What came, until the session took it.
    heard: Waiting<KEPT>,
    /// The last frame that came gets its status once there is room for one more. Until then none may come.
    is_owed: bool,
    /// What the session says and did not go out yet.
    said: Waiting<MOST>,
    message: Message,
    /// The last frame went out, and its status did not come.
    is_unconfirmed: bool,
    /// Since when something waits to go out behind it.
    waits_since: u64,
}

impl Talk {
    pub(crate) const fn new() -> Self {
        Self {
            heard: Waiting::new(),
            is_owed: false,
            said: Waiting::new(),
            message: Message::Start { length: 0, shift: 0 },
            is_unconfirmed: false,
            waits_since: 0,
        }
    }

    pub(crate) fn heard(&self) -> &[u8] {
        self.heard.bytes()
    }

    /// True when the frame that waited for its status gets it now.
    pub(crate) fn took(&mut self, length: usize) -> bool {
        self.heard.drop_first(length);
        let is_paid = self.is_owed && self.heard.room() >= MOST;
        self.is_owed &= !is_paid;
        is_paid
    }

    pub(crate) fn say(&mut self, now: u64, fill: impl FnOnce(&mut [u8]) -> usize) {
        if self.said.room() == 0 {
            return;
        }
        if self.said.bytes().is_empty() {
            self.waits_since = now;
        }
        self.said.fill(fill);
    }
}

impl Sessions for Talk {
    const ARE_POSSIBLE: bool = true;

    fn clear(&mut self) {
        *self = Self::new();
    }

    fn close(&mut self) {
        *self = Self { is_unconfirmed: self.is_unconfirmed, ..Self::new() };
    }

    fn hear(&mut self, data: &Data) -> bool {
        self.heard.fill(|room| {
            room.iter_mut().zip(data.iter()).for_each(|(place, byte)| *place = *byte);
            data.len()
        });
        self.is_owed = self.heard.room() < MOST;
        !self.is_owed
    }

    fn is_owed(&self) -> bool {
        self.is_owed
    }

    fn next(&mut self, now: u64) -> Option<Data> {
        if self.is_unconfirmed || self.said.bytes().is_empty() {
            return None;
        }
        let length = self.message.end(self.said.bytes());
        let data = Data::first_of(&self.said.bytes()[..length]);
        self.said.drop_first(length);
        self.is_unconfirmed = true;
        self.waits_since = now;
        Some(data)
    }

    fn confirm(&mut self) {
        self.is_unconfirmed = false;
    }

    fn is_confirmed(&self) -> bool {
        !self.is_unconfirmed
    }

    fn gives_up_at(&self) -> Option<u64> {
        (self.is_unconfirmed && !self.said.bytes().is_empty()).then_some(self.waits_since + SILENCE)
    }
}

/// Bytes that wait, the first one first.
struct Waiting<const SIZE: usize> {
    bytes: [u8; SIZE],
    length: usize,
}

impl<const SIZE: usize> Waiting<SIZE> {
    const fn new() -> Self {
        Self { bytes: [0; SIZE], length: 0 }
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    fn room(&self) -> usize {
        SIZE - self.length
    }

    /// `fill` puts bytes in the room, and gives their length.
    fn fill(&mut self, fill: impl FnOnce(&mut [u8]) -> usize) {
        let length = fill(&mut self.bytes[self.length..]);
        self.length += length.min(self.room());
    }

    fn drop_first(&mut self, length: usize) {
        let length = length.min(self.length);
        self.bytes.copy_within(length..self.length, 0);
        self.length -= length;
    }
}

/// Where the message that is being said is. Each starts with its length, as a varint of protobuf.
///
/// A frame never has the end of one and the start of the next. The Video Game Module forgets what is left of a frame when a
/// message ends in it, and never confirms it (Read: `expansion_receive_rpc_message` in `app/uart.c` of its firmware).
enum Message {
    Start { length: u32, shift: u32 },
    Inside { left: u32 },
}

impl Message {
    /// How many of these bytes are of this message.
    fn end(&mut self, bytes: &[u8]) -> usize {
        let mut place = 0;
        while let Self::Start { length, shift } = *self {
            let Some(byte) = bytes.get(place) else { return place };
            place += 1;
            let length = length | u32::from(byte & 0x7F).checked_shl(shift).unwrap_or(0);
            *self = if byte & 0x80 == 0 {
                Self::Inside { left: length }
            } else {
                Self::Start { length, shift: shift.saturating_add(7) }
            };
        }
        if let Self::Inside { left } = self {
            let here = (bytes.len() - place).min(*left as usize);
            place += here;
            *left -= here as u32;
            if *left == 0 {
                *self = Self::Start { length: 0, shift: 0 };
            }
        }
        place
    }
}
