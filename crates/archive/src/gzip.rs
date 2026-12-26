// SPDX-License-Identifier: GPL-3.0-only

use miniz_oxide::inflate::{
    TINFLStatus,
    core::{DecompressorOxide, decompress, inflate_flags::TINFL_FLAG_HAS_MORE_INPUT},
};
use oxiflipper_hash::Crc32;

use crate::{Damaged, WINDOW};

/// Reads what is around the packed bytes, and compares their sum (RFC 1952).
pub(crate) struct Gzip {
    part: GzipPart,
    /// The bytes of this part that came until now, or the last ones of it.
    seen: [u8; 10],
    count: usize,
    flags: u8,
    sum: Crc32,
    length: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GzipPart {
    Head,
    ExtraLength,
    Extra(u16),
    Name,
    Comment,
    HeadSum,
    Body,
    Tail,
    Over,
}

impl Gzip {
    pub(crate) const fn new() -> Self {
        Self { part: GzipPart::Head, seen: [0; 10], count: 0, flags: 0, sum: Crc32::new(), length: 0 }
    }

    pub(crate) fn finish(&self) -> Result<(), Damaged> {
        if self.part == GzipPart::Over { Ok(()) } else { Err(Damaged) }
    }

    /// How many bytes there are now from `at` on.
    pub(crate) fn next(
        &mut self,
        input: &mut &[u8],
        window: &mut [u8; WINDOW],
        at: usize,
        inflate: &mut DecompressorOxide,
    ) -> Result<usize, Damaged> {
        const HAS_HEAD_SUM: u8 = 2;
        const HAS_EXTRA: u8 = 4;
        const HAS_NAME: u8 = 8;
        const HAS_COMMENT: u8 = 16;
        while !input.is_empty() {
            if self.part == GzipPart::Body {
                let (status, taken, count) = decompress(inflate, input, window, at, TINFL_FLAG_HAS_MORE_INPUT);
                *input = &input[taken..];
                self.sum.add(&window[at..at + count]);
                self.length = self.length.wrapping_add(count as u32);
                match status {
                    TINFLStatus::Done => (self.part, self.count) = (GzipPart::Tail, 0),
                    TINFLStatus::NeedsMoreInput | TINFLStatus::HasMoreOutput => {}
                    _ => return Err(Damaged),
                }
                if count > 0 || input.is_empty() {
                    return Ok(count);
                }
                continue;
            }
            let (byte, rest) = input.split_first().ok_or(Damaged)?;
            *input = rest;
            let place = self.count.min(self.seen.len() - 1);
            self.seen[place] = *byte;
            self.count += 1;
            let is_done = match self.part {
                GzipPart::Head => self.count == 10,
                GzipPart::ExtraLength | GzipPart::HeadSum => self.count == 2,
                GzipPart::Extra(length) => self.count == length.into(),
                GzipPart::Name | GzipPart::Comment => *byte == 0,
                GzipPart::Tail => self.count == 8,
                GzipPart::Body | GzipPart::Over => return Err(Damaged),
            };
            if !is_done {
                continue;
            }
            let [a, b, c, d, e, f, g, h, ..] = self.seen;
            let length = u16::from_le_bytes([a, b]);
            match self.part {
                GzipPart::Head if [a, b, c] == [0x1f, 0x8b, 8] => self.flags = d,
                GzipPart::Tail
                    if u32::from_le_bytes([a, b, c, d]) == self.sum.sum()
                        && u32::from_le_bytes([e, f, g, h]) == self.length => {}
                GzipPart::Head | GzipPart::Tail => return Err(Damaged),
                _ => {}
            }
            let has = |flag| self.flags & flag != 0;
            self.count = 0;
            self.part = match self.part {
                GzipPart::Head if has(HAS_EXTRA) => GzipPart::ExtraLength,
                GzipPart::ExtraLength if length > 0 => GzipPart::Extra(length),
                GzipPart::Head | GzipPart::ExtraLength | GzipPart::Extra(_) if has(HAS_NAME) => GzipPart::Name,
                GzipPart::Head | GzipPart::ExtraLength | GzipPart::Extra(_) | GzipPart::Name if has(HAS_COMMENT) => {
                    GzipPart::Comment
                }
                GzipPart::Tail | GzipPart::Over => GzipPart::Over,
                GzipPart::HeadSum | GzipPart::Body => GzipPart::Body,
                _ if has(HAS_HEAD_SUM) => GzipPart::HeadSum,
                _ => GzipPart::Body,
            };
            if self.part == GzipPart::Body {
                inflate.init();
            }
        }
        Ok(0)
    }
}
