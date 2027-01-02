// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Nfc, Refusal,
    nfc::{Checksum, Frame, Front, a},
};

/// The pages before the memory and after it.
const BEFORE: usize = 4;
const AFTER: usize = 5;
/// The most pages that a tag of these has.
const PAGES: usize = 231;
/// How many pages are for the memory, how many of them the tag says that a message has, in steps of two, and the number
/// that is its size: NTAG213, 215 and 216.
const TAGS: [(usize, u8, u8); 3] = [(36, 0x12, 0x0F), (126, 0x3E, 0x11), (222, 0x6D, 0x13)];

/// An NTAG21x that the device is. It is the smallest one that has room for what is in its memory, and no reader can write to
/// it.
pub struct Ntag {
    all: [u8; PAGES * 4],
}

impl Ntag {
    /// The most bytes that one has free to use.
    pub const LONGEST: usize = 888;
    pub const EMPTY: Self = Self { all: [0; _] };

    /// What is free to use, which begins at page 4.
    pub fn memory(&mut self) -> &mut [u8] {
        &mut self.all[BEFORE * 4..][..Self::LONGEST]
    }

    /// From now on the device is this tag, with so much of its memory. It begins as [`Nfc::be`] does.
    ///
    /// The number of such a tag begins with 4, which is that of NXP.
    pub fn be(&mut self, nfc: &mut dyn Nfc, id: [u8; 7], length: usize) -> Result<(), Refusal> {
        let tag = TAGS.into_iter().find(|(pages, ..)| length <= pages * 4);
        let (pages, room, size) = tag.ok_or(Refusal::NotPossible)?;
        let uid = a::Uid::Seven(id);
        nfc.be(Front::A(a::Identity { uid, atqa: [0, 0x44], sak: 0 }))?;

        let [a, b, c, d, e, f, g] = id;
        let (start, rest) = self.all.split_at_mut(BEFORE * 4);
        // The number with its two checks, the locks of the first pages and of the locks themselves, and what a phone looks for:
        // it is for messages, has so much room, and nobody writes to it.
        start.copy_from_slice(&[
            a,
            b,
            c,
            0x88 ^ a ^ b ^ c,
            d,
            e,
            f,
            g,
            d ^ e ^ f ^ g,
            0x48,
            0xFF,
            0xFF,
            0xE1,
            0x10,
            room,
            0x0F,
        ]);
        let (free, end) = rest.split_at_mut(pages * 4);
        free[length..].fill(0);
        // The locks of the other pages, and the settings, which are closed as well, or a password would close the tag.
        end[..12].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xBD, 4, 0, 0, 0xFF, 0x40, 5, 0, 0]);
        nfc.prepare_pages(&self.all[..(BEFORE + pages + AFTER) * 4])?;

        let mut answer = |question: &[u8], bytes: &[u8]| {
            let mut frame = Frame::new();
            frame.extend(bytes);
            frame.push_checksum(Checksum::A);
            nfc.prepare(question, Some(&frame))
        };
        answer(&[0x60], &[0, 4, 4, 2, 1, 0, size, 3])?;
        // It has no signature of NXP to show.
        answer(&[0x3C], &[0; 32])?;
        nfc.prepare(&[], Some(&Frame::short(0, 4)))
    }
}
