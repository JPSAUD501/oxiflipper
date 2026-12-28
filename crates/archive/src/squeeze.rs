// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Tokens,
    heatshrink::{Packer, Token},
};

/// What [`squeeze`] gives.
pub struct Squeeze<'a> {
    head: [u8; 4],
    /// How much of the head came until now.
    given: usize,
    /// Without it the bytes are as they are.
    packer: Option<Packer<'a>>,
    bytes: &'a [u8],
}

/// Packs up to 64 KB as upstream does its pictures: 00 and the bytes as they are, or, when that is shorter, 01 00, the
/// length of the rest in 16 bits, and heatshrink.
pub fn squeeze(bytes: &[u8]) -> Squeeze<'_> {
    let length = Packer::new(bytes).count();
    match u16::try_from(length).ok().filter(|_| 4 + length < 1 + bytes.len()) {
        Some(length) => {
            let [low, high] = length.to_le_bytes();
            Squeeze { head: [1, 0, low, high], given: 0, packer: Some(Packer::new(bytes)), bytes: &[] }
        }
        // Only the last byte of the head is there.
        None => Squeeze { head: [0; 4], given: 3, packer: None, bytes },
    }
}

impl Iterator for Squeeze<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if let Some(byte) = self.head.get(self.given) {
            self.given += 1;
            return Some(*byte);
        }
        match &mut self.packer {
            Some(packer) => packer.next(),
            None => self.bytes.split_off_first().copied(),
        }
    }
}

/// Unpacks what [`squeeze`] gave, until it ends or `room` is full, and says how much that was. It takes no more bytes
/// than it needs. None is that not even the start was there.
pub fn expand(bytes: &mut dyn Iterator<Item = u8>, room: &mut [u8]) -> Option<usize> {
    if bytes.next()? == 0 {
        return Some(room.iter_mut().map_while(|place| bytes.next().map(|byte| *place = byte)).count());
    }
    let (_, low, high) = (bytes.next()?, bytes.next()?, bytes.next()?);
    let mut packed = bytes.take(u16::from_le_bytes([low, high]).into());
    let mut tokens = Tokens::OF_PICTURES;
    let mut at = 0;
    while at < room.len()
        && let Some(token) = tokens.next(&mut packed)
    {
        match token {
            Token::Byte(byte) => {
                room[at] = byte;
                at += 1;
            }
            Token::Copy { back, count } => {
                let end = room.len().min(at + count);
                for to in at..end {
                    room[to] = to.checked_sub(back).map_or(0, |from| room[from]);
                }
                at = end;
            }
        }
    }
    Some(at)
}
