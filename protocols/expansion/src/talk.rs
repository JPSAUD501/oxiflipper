// SPDX-License-Identifier: GPL-3.0-only

use crate::SILENCE;
use crate::frame::{Data, MOST};

/// What goes through a session, both ways, one frame at a time.
pub(crate) struct Talk {
    /// What came, until the session took all of it.
    heard: Option<Data>,
    taken: usize,
    /// What the session says and did not go out yet.
    said: [u8; MOST],
    filled: usize,
    message: Message,
    /// The last frame went out, and its status did not come.
    is_unconfirmed: bool,
    /// Since when something waits to go out behind it.
    waits_since: u64,
}

impl Talk {
    pub(crate) const fn new() -> Self {
        Self {
            heard: None,
            taken: 0,
            said: [0; MOST],
            filled: 0,
            message: Message::Start { length: 0, shift: 0 },
            is_unconfirmed: false,
            waits_since: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::new();
    }

    /// The session is over. A status that was on its way to the last frame can still come.
    pub(crate) fn close(&mut self) {
        *self = Self { is_unconfirmed: self.is_unconfirmed, ..Self::new() };
    }

    /// True when it carried nothing, and so needs nobody to take it.
    pub(crate) fn hear(&mut self, data: Data) -> bool {
        self.taken = 0;
        self.heard = (!data.is_empty()).then_some(data);
        self.heard.is_none()
    }

    pub(crate) fn heard(&self) -> &[u8] {
        self.heard.as_ref().map_or(&[], |data| &data[self.taken..])
    }

    /// The session has not taken all that came.
    pub(crate) fn is_full(&self) -> bool {
        self.heard.is_some()
    }

    /// True when that was the rest of what came.
    pub(crate) fn took(&mut self, length: usize) -> bool {
        let is_all = !self.heard().is_empty() && length >= self.heard().len();
        self.taken += length;
        if is_all {
            self.heard = None;
        }
        is_all
    }

    pub(crate) fn say(&mut self, now: u64, fill: impl FnOnce(&mut [u8]) -> usize) {
        let room = &mut self.said[self.filled..];
        if room.is_empty() {
            return;
        }
        let length = fill(room).min(room.len());
        if self.filled == 0 {
            self.waits_since = now;
        }
        self.filled += length;
    }

    pub(crate) fn next(&mut self, now: u64) -> Option<Data> {
        if self.is_unconfirmed || self.filled == 0 {
            return None;
        }
        let length = self.message.end(&self.said[..self.filled]);
        let data = Data::first_of(&self.said[..length]);
        self.said.copy_within(length..self.filled, 0);
        self.filled -= length;
        self.is_unconfirmed = true;
        self.waits_since = now;
        Some(data)
    }

    pub(crate) fn confirm(&mut self) {
        self.is_unconfirmed = false;
    }

    pub(crate) fn is_confirmed(&self) -> bool {
        !self.is_unconfirmed
    }

    /// A frame that nobody confirmed is only missed when there is more to say, as Momentum has it: a module confirms what it
    /// read, and it may read when it has the time.
    pub(crate) fn gives_up_at(&self) -> Option<u64> {
        (self.is_unconfirmed && self.filled > 0).then_some(self.waits_since + SILENCE)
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
