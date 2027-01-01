// SPDX-License-Identifier: GPL-3.0-only

//! What a frame does to a card that an app says it to. The app has the protocol, and so could do anything with it. Here is
//! the little that the firmware has to know of each: what only looks, and what nobody can ever take back.

use crate::{Frame, Technology};

/// What a frame does to the card that hears it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Weight {
    /// Nothing that stays.
    Looks,
    /// It writes, or nobody here knows what it does.
    Changes,
    /// It locks something for ever, or ends the card.
    Final,
}

use Weight::{Changes, Final, Looks};

/// What the last tag of type 2 said of itself, because the places that lock are others in each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KnownTag {
    /// The byte of its version that says how large it is. None is that it did not say, or is one that nobody here knows.
    /// What locks any of them is then taken for what locks this one.
    size: Option<u8>,
    /// Its settings say that it counts no wrong passwords. One that does can lock itself for ever after a few.
    counts_nothing: bool,
}

/// The password that most tags leave their maker with.
const FACTORY: [u8; 4] = [0xFF; 4];

/// The size of a tag, the page that locks its later pages, and the page with the bit that closes its settings. Zero is that
/// it has no such page. From the datasheets of NXP: MF0UL11 and MF0UL21, NTAG213, 215 and 216. The last is the Ultralight C,
/// which has no version.
const TAGS: [(Option<u8>, u8, u8); 6] = [
    (Some(0x0B), 0, 0x11),
    (Some(0x0E), 0x24, 0x26),
    (Some(0x0F), 0x28, 0x2A),
    (Some(0x11), 0x82, 0x84),
    (Some(0x13), 0xE2, 0xE4),
    (None, 0x28, 0),
];

impl KnownTag {
    /// Nothing was said yet.
    pub const NONE: Self = Self { size: None, counts_nothing: false };

    /// The card gave this answer, or none.
    pub fn heard(&mut self, technology: Technology, question: &Frame, answer: &Frame) {
        let answer = answer.bytes();
        match *question.bytes() {
            _ if technology != Technology::A || question.bits() == 7 => *self = Self::NONE,
            [0x60, _, _] => {
                let size = answer.get(6).copied();
                *self =
                    Self { size: size.filter(|size| TAGS.iter().any(|(own, ..)| *own == Some(*size))), ..Self::NONE };
            }
            // A shorter answer is a no.
            [0x30 | 0x3A, first, ..] if self.size.is_some() && answer.len() > 4 => {
                let settings = TAGS.iter().find(|(size, ..)| *size == self.size).map_or(0, |(.., page)| *page);
                let at = settings.checked_sub(first).map(|page| usize::from(page) * 4);
                // Its last three bits are how many it takes.
                if let Some(access) = at.and_then(|at| answer.get(at)) {
                    self.counts_nothing = access & 0x07 == 0;
                }
            }
            _ => {}
        }
    }

    pub fn weigh(self, technology: Technology, frame: &Frame) -> Weight {
        let bytes = frame.bytes();
        match technology {
            // Bits that no standard has may be anything.
            _ if frame.has_own_parity() => Changes,
            Technology::A if frame.bits() == 7 => Looks,
            Technology::A => self.type_a(bytes),
            Technology::B => type_b(bytes),
            Technology::F => felica(bytes),
            Technology::V => iso15693(bytes),
        }
    }

    fn type_a(self, bytes: &[u8]) -> Weight {
        match *bytes {
            // To choose a card, to send it to sleep, and to agree on how to talk.
            [0x93 | 0x95 | 0x97, ..] | [0x50, 0, ..] | [0xD0..=0xE0, ..] => Looks,
            [0x30 | 0x39 | 0x3C | 0x3E, _, _, _] | [0x3A, _, _, _, _] | [0x60, _, _] => Looks,
            // The start of the login of an Ultralight C, which says which one it is. Only the next frame has to do with the key.
            [0x1A, 0, _, _] => Looks,
            [0x1B, ref password @ .., _, _] if password == FACTORY && self.counts_nothing => Looks,
            [0xA2, page, a, b, c, d, ..] => self.page(page, [a, b, c, d]),
            // The first half of the older way to write has only the page.
            [0xA0, page, _, _] if self.page(page, [0xFF; 4]) == Final => Final,
            // The signature of its maker.
            [0xAC, ..] => Final,
            _ => iso14443_4(bytes),
        }
    }

    /// What goes to a page of four bytes of such a tag.
    fn page(self, page: u8, [a, b, c, d]: [u8; 4]) -> Weight {
        let is_final = match page {
            2 => c | d != 0,
            // Its bits only ever go from 0 to 1.
            3 => a | b | c | d != 0,
            _ => TAGS.iter().any(|&(size, lock, closes)| {
                (self.size.is_none() || self.size == size)
                    && (page == lock && a | b | c != 0 || closes == page && closes != 0 && a & 0x40 != 0)
            }),
        };
        if is_final { Final } else { Changes }
    }
}

fn type_b(bytes: &[u8]) -> Weight {
    match *bytes {
        // The ST25TB have commands as short as these. In them 09 writes a block, FF is the one that locks the others, and
        // the first seven can each be used up.
        [0x06 | 0x0E, _, _, _] | [0x0B | 0x0C | 0x0F, _, _] | [0x08, _, _, _] => Looks,
        [0x09, 0xFF | 0..=6, _, _, _, _, _, _] => Final,
        [0x09, _, _, _, _, _, _, _] => Changes,
        [0x05 | 0x1D | 0x50, ..] => Looks,
        _ => iso14443_4(bytes),
    }
}

/// A block of ISO 14443-4, in which a card of files hears its command.
fn iso14443_4(bytes: &[u8]) -> Weight {
    let Some((&start, rest)) = bytes.split_first() else { return Changes };
    match start {
        0xA2 | 0xA3 | 0xB2 | 0xB3 | 0xAA | 0xAB | 0xBA | 0xBB | 0xC2 | 0xCA | 0xF2 | 0xFA => Looks,
        // A command in several pieces cannot be read from one of them.
        0x02 | 0x03 | 0x06 | 0x07 | 0x0A | 0x0B | 0x0E | 0x0F => {
            let before = usize::from(start & 0x08 != 0) + usize::from(start & 0x04 != 0);
            command(rest.get(before..rest.len().saturating_sub(2)).unwrap_or(&[]))
        }
        _ => Changes,
    }
}

/// The commands of ISO 7816 and those of the DESFire, which may also come in the clothes of the former.
fn command(bytes: &[u8]) -> Weight {
    match *bytes {
        [0x00 | 0x80, 0xA4 | 0xB0 | 0xB2 | 0xCA | 0xCB | 0xA8 | 0xC0 | 0x84, _, _, ..] => Looks,
        [0x00 | 0x80, _, _, _, ..] => Changes,
        [0x90, instruction, _, _, ..] | [instruction, ..] => match instruction {
            0x60 | 0x64 | 0x6A | 0x6C..=0x6F | 0xF5 | 0x43 | 0x45 | 0xBD | 0xAD | 0xBB | 0xAB | 0x5A | 0x61 | 0x51 => {
                Looks
            }
            // The next part of an answer, or of something that is written.
            0xAF if bytes.len() == 1 || bytes == [0x90, 0xAF, 0, 0, 0] => Looks,
            // The settings of a card, of its keys and of a file can close it for ever.
            0x54 | 0x5C | 0x5F => Final,
            _ => Changes,
        },
        [] => Looks,
    }
}

fn felica(bytes: &[u8]) -> Weight {
    match *bytes {
        [_, 0x00 | 0x02 | 0x04 | 0x06 | 0x0A | 0x0C | 0x32, ..] => Looks,
        // The block 88 of the FeliCa Lite says what can be written, and that only once. The list of blocks is after the
        // number of the card, the services and how many blocks there are.
        [_, 0x08, _, _, _, _, _, _, _, _, services, ref rest @ ..] => {
            let list = rest.get(2 * usize::from(services)..).unwrap_or(&[]);
            let Some((&count, mut list)) = list.split_first() else { return Changes };
            for _ in 0..count {
                let (number, length) = match *list {
                    [start, number, ..] if start & 0x80 != 0 => (u16::from(number), 2),
                    [_, low, high, ..] => (u16::from_le_bytes([low, high]), 3),
                    _ => return Changes,
                };
                if number == 0x88 {
                    return Final;
                }
                list = &list[length..];
            }
            Changes
        }
        _ => Changes,
    }
}

fn iso15693(bytes: &[u8]) -> Weight {
    match *bytes {
        // Only the end of a frame, which asks for the next card.
        [] => Looks,
        [_, 0x01 | 0x02 | 0x20 | 0x23 | 0x25 | 0x26 | 0x2B | 0x2C | 0xA0 | 0xA5 | 0xAB | 0xB0 | 0xB2 | 0xBD, ..] => {
            Looks
        }
        // A block, its two numbers, and of a SLIX its alarm, its passwords and its pages. The last two end the card, and its
        // two passwords.
        [_, 0x22 | 0x28 | 0x2A | 0xA4 | 0xA6 | 0xB5 | 0xB7 | 0xB9 | 0xBB, ..] => Final,
        _ => Changes,
    }
}

#[cfg(test)]
mod tests;
