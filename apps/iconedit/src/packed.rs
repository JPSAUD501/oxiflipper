// SPDX-License-Identifier: GPL-3.0-only

//! A frame as the firmware packs its icons: 00 and the rows as they are, or, when that is shorter, 01 00, the length of
//! the rest in 16 bits, and heatshrink with a window of 8 bits and a look ahead of 4.

const WINDOW: usize = 1 << 8;
const AHEAD: usize = 1 << 4;
/// A copy takes 13 bits and a byte takes 9, so a single byte is never copied.
const LEAST: usize = 2;

pub fn icon(rows: &[u8]) -> impl Iterator<Item = u8> {
    let length = Packer::new(rows).count();
    let is_packed = 4 + length < 1 + rows.len();
    let [low, high] = (length as u16).to_le_bytes();
    let (packed, plain) = if is_packed { (rows, &[][..]) } else { (&[][..], rows) };
    let head = [1, 0, low, high].into_iter().take(if is_packed { 4 } else { 0 });
    let head = head.chain((!is_packed).then_some(0));
    head.chain(Packer::new(packed)).chain(plain.iter().copied())
}

/// Fills `rows` with what was packed as an icon, and says whether there was enough. The rest stays as it is.
pub fn open_icon(bytes: &mut dyn Iterator<Item = u8>, rows: &mut [u8]) -> bool {
    match bytes.next() {
        Some(1) => {
            let (Some(_), Some(low), Some(high)) = (bytes.next(), bytes.next(), bytes.next()) else { return false };
            unpack(&mut bytes.take(u16::from_le_bytes([low, high]).into()), rows).is_some()
        }
        Some(_) => rows.iter_mut().all(|row| bytes.next().map(|byte| *row = byte).is_some()),
        None => false,
    }
}

struct Packer<'a> {
    bytes: &'a [u8],
    at: usize,
    /// The lowest `count` are still to be given, from the highest of them on.
    bits: u32,
    count: u32,
}

impl<'a> Packer<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0, bits: 0, count: 0 }
    }

    /// How far back the longest copy is, and how long it is. Of two that are as long it is the nearest.
    fn copy(&self) -> Option<(usize, usize)> {
        let most = AHEAD.min(self.bytes.len() - self.at);
        // Before the first byte there is a window of zeros.
        let before = |at: usize, back| at.checked_sub(back).map_or(0, |at| self.bytes[at]);
        let mut best = (0, LEAST - 1);
        for back in 1..=WINDOW {
            let ahead = self.at..self.at + most;
            let length = ahead.take_while(|at| before(*at, back) == self.bytes[*at]).count();
            if length > best.1 {
                best = (back, length);
            }
        }
        (best.0 > 0).then_some(best)
    }

    fn push(&mut self, bits: u32, count: u32) {
        self.bits = self.bits << count | bits;
        self.count += count;
    }
}

impl Iterator for Packer<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.count < 8 && self.at < self.bytes.len() {
            if let Some((back, length)) = self.copy() {
                self.push((back as u32 - 1) << 4 | (length as u32 - 1), 13);
                self.at += length;
            } else {
                self.push(1 << 8 | u32::from(self.bytes[self.at]), 9);
                self.at += 1;
            }
        }
        if self.count == 0 {
            return None;
        }
        // The last byte ends with zeros.
        self.push(0, 8_u32.saturating_sub(self.count));
        self.count -= 8;
        Some((self.bits >> self.count) as u8)
    }
}

/// None is that it ended before `rows` was full.
fn unpack(bytes: &mut dyn Iterator<Item = u8>, rows: &mut [u8]) -> Option<()> {
    let (mut bits, mut count) = (0_u32, 0);
    let mut take = |wanted: u32| {
        while count < wanted {
            bits = bits << 8 | u32::from(bytes.next()?);
            count += 8;
        }
        count -= wanted;
        Some((bits >> count) as usize & ((1 << wanted) - 1))
    };
    let mut at = 0;
    while at < rows.len() {
        if take(1)? == 1 {
            rows[at] = take(8)? as u8;
            at += 1;
        } else {
            let (back, length) = (take(8)? + 1, take(4)? + 1);
            for to in at..(at + length).min(rows.len()) {
                rows[to] = to.checked_sub(back).map_or(0, |from| rows[from]);
            }
            at += length;
        }
    }
    Some(())
}
