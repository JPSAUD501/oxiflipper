// SPDX-License-Identifier: GPL-3.0-only

//! T-mobilitat, of Barcelona, as Metroflip knows it. The number is all that it says without a key.

use oxiflipper_nfc::blocks::Ats;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TMobilitat {
    pub number: u32,
}

const START: &[u8] = &[0x2A, 0x26];

impl TMobilitat {
    pub fn new(ats: &Ats) -> Option<Self> {
        let rest = ats.historical().strip_prefix(START)?;
        rest.last_chunk().map(|number| Self { number: u32::from_be_bytes(*number) })
    }
}
