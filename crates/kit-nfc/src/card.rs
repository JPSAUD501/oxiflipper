// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_kit::Family;

/// What a card says of itself before anybody asks it for more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NfcCard {
    pub family: Family,
    pub id: CardId,
    /// The first answer of a card of ISO 14443 A, ATQA and SAK. None for the others.
    pub kind: Option<([u8; 2], u8)>,
}

/// The number of a card. It has from 1 to 10 bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CardId {
    bytes: [u8; 10],
    length: u8,
}

impl CardId {
    /// None when it is empty or longer than a card has it.
    pub const fn new(id: &[u8]) -> Option<Self> {
        let mut bytes = [0; 10];
        if id.is_empty() || id.len() > bytes.len() {
            return None;
        }
        let mut at = 0;
        while at < id.len() {
            bytes[at] = id[at];
            at += 1;
        }
        Some(Self { bytes, length: id.len() as u8 })
    }

    pub fn as_slice(&self) -> &[u8] {
        self.bytes.get(..usize::from(self.length)).unwrap_or(&[])
    }
}

impl fmt::Debug for CardId {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{:02X?}", self.as_slice())
    }
}
