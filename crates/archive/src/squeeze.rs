// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Tokens,
    heatshrink::{Packer, Token},
};

/// Packs up to 64 KB as upstream does its pictures: 00 and the bytes as they are, or, when that is shorter, 01 00, the
/// length of the rest in 16 bits, and heatshrink.
pub fn squeeze(bytes: &[u8]) -> impl Iterator<Item = u8> {
    let length = Packer::new(bytes).count();
    let packed_length = u16::try_from(length).ok().filter(|_| 4 + length < 1 + bytes.len());
    let [low, high] = packed_length.unwrap_or(0).to_le_bytes();
    let is_packed = packed_length.is_some();
    let (packed, plain) = if is_packed { (bytes, &[][..]) } else { (&[][..], bytes) };
    let head = [1, 0, low, high].into_iter().take(if is_packed { 4 } else { 0 });
    let head = head.chain((!is_packed).then_some(0));
    head.chain(Packer::new(packed)).chain(plain.iter().copied())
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
