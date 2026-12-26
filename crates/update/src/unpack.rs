// SPDX-License-Identifier: GPL-3.0-only

use miniz_oxide::inflate::{
    TINFLStatus,
    core::{DecompressorOxide, decompress, inflate_flags::TINFL_FLAG_HAS_MORE_INPUT},
};
use oxiflipper_rescue::{Crc, PAGE};

/// The archive is not what someone packed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Damaged;

/// The memory to unpack an archive, about 45 KB. There is one, and it is made to live in a `static`.
pub struct Workspace {
    /// What was unpacked last. Both formats copy from it, and gzip up to 32 KB back. Between two archives it is a
    /// [`Desk`].
    window: [[u8; PAGE]; WINDOW / PAGE],
    inflate: Inflate,
    input: [u8; INPUT],
}

/// The memory to read, check and copy whatever is not packed.
pub struct Desk<'r> {
    pub(crate) input: &'r mut [u8; PAGE],
    pub(crate) page: &'r mut [u8; PAGE],
}

impl<'r> Desk<'r> {
    pub const ROOM: [[u8; PAGE]; 2] = [[0; PAGE]; 2];

    pub const fn new([input, page]: &'r mut [[u8; PAGE]; 2]) -> Self {
        Self { input, page }
    }
}

/// All of a [`Workspace`] is zeros before it is used, so the updater does not have to bring it along.
#[repr(u8)]
#[allow(clippy::large_enum_variant, reason = "there is one, and it has its place from the start")]
enum Inflate {
    Later = 0,
    Now(DecompressorOxide),
}

const WINDOW: usize = 32 * 1024;
const INPUT: usize = 2048;
/// The most that comes out at once, so that a file is written while the next bytes come.
const AT_ONCE: usize = 8 * 1024;

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub const fn new() -> Self {
        Self { window: [[0; PAGE]; WINDOW / PAGE], inflate: Inflate::Later, input: [0; INPUT] }
    }
}

/// Unpacks an archive as it comes. The name of the file says how it was packed, as in Momentum.
pub struct Unpacker {
    packing: Packing,
    /// Where the next byte goes in the window.
    at: usize,
}

enum Packing {
    Nothing,
    Gzip(Gzip),
    Heatshrink(Heatshrink),
}

struct Gzip {
    part: GzipPart,
    /// The bytes of this part that came until now, or the last ones of it.
    seen: [u8; 10],
    count: usize,
    flags: u8,
    sum: Crc,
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

/// The packing of Momentum's own archives: a bit that says whether a letter follows, or where in the window to copy
/// from and how much.
struct Heatshrink {
    head: [u8; 7],
    count: usize,
    bits: u32,
    held: u32,
    /// What is still to be copied: how far back, and how much.
    copy: (usize, usize),
}

impl Heatshrink {
    /// **Read** in `lib/toolbox/compress.c`: the mark, version 1, and the two sizes in bits.
    const MARK: [u8; 5] = [0x48, 0x53, 0x44, 0x53, 1];

    fn sizes(&self) -> Result<(u32, u32), Damaged> {
        let [mark @ .., window, ahead] = self.head;
        let is_known = mark == Self::MARK && (4..=15).contains(&window) && (3..window).contains(&ahead);
        if is_known { Ok((window.into(), ahead.into())) } else { Err(Damaged) }
    }

    fn take(&mut self, count: u32) -> usize {
        self.held -= count;
        (self.bits >> self.held & ((1 << count) - 1)) as usize
    }
}

impl Unpacker {
    pub fn new(name: &str) -> Self {
        let packing = if name.ends_with(".ths") {
            Packing::Heatshrink(Heatshrink { head: [0; 7], count: 0, bits: 0, held: 0, copy: (0, 0) })
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            let (part, sum) = (GzipPart::Head, Crc::new());
            Packing::Gzip(Gzip { part, seen: [0; 10], count: 0, flags: 0, sum, length: 0 })
        } else {
            Packing::Nothing
        };
        Self { packing, at: 0 }
    }

    /// Takes from the start of `input` what it needs for the next bytes. When it gives none, it took everything.
    pub(crate) fn next<'w>(
        &mut self,
        input: &mut &[u8],
        window: &'w mut [u8],
        inflate: &mut DecompressorOxide,
    ) -> Result<&'w [u8], Damaged> {
        let at = self.at;
        let count = match &mut self.packing {
            Packing::Nothing => {
                let (now, later) = input.split_at(input.len().min(AT_ONCE).min(WINDOW - at));
                window[at..at + now.len()].copy_from_slice(now);
                *input = later;
                now.len()
            }
            Packing::Gzip(gzip) => gzip.next(input, window, at, inflate)?,
            Packing::Heatshrink(heatshrink) => heatshrink.next(input, window, at)?,
        };
        self.at = (at + count) % WINDOW;
        Ok(&window[at..at + count])
    }

    /// Nothing more comes. Says whether that was all of it.
    pub fn finish(&self) -> Result<(), Damaged> {
        let is_over = match &self.packing {
            Packing::Nothing => true,
            Packing::Gzip(gzip) => gzip.part == GzipPart::Over,
            // It has neither a length nor a sum. What is left over only fills the last byte.
            Packing::Heatshrink(heatshrink) => heatshrink.count == heatshrink.head.len() && heatshrink.held < 8,
        };
        if is_over { Ok(()) } else { Err(Damaged) }
    }
}

impl Workspace {
    /// The next bytes that an archive has for these.
    pub fn unpack<'w>(&'w mut self, unpacker: &mut Unpacker, input: &mut &[u8]) -> Result<&'w [u8], Damaged> {
        unpacker.next(input, self.window.as_flattened_mut(), self.inflate.get())
    }

    pub(crate) fn parts(&mut self) -> (&mut [u8; INPUT], &mut [u8], &mut DecompressorOxide) {
        (&mut self.input, self.window.as_flattened_mut(), self.inflate.get())
    }

    /// For what comes before an archive is unpacked, or after it.
    pub const fn desk(&mut self) -> Desk<'_> {
        let [input, page, ..] = &mut self.window;
        Desk { input, page }
    }

    /// Without this it is done when the first archive comes, and takes 10 KB of the stack while there is less left.
    pub fn prepare(&mut self) {
        self.inflate.get();
    }
}

impl Inflate {
    /// Not a part of who calls it, because 10 KB are on the stack while this runs.
    #[inline(never)]
    fn get(&mut self) -> &mut DecompressorOxide {
        if let Self::Later = self {
            *self = Self::Now(DecompressorOxide::new());
        }
        match self {
            Self::Now(inflate) => inflate,
            Self::Later => unreachable!("it was just made"),
        }
    }
}

impl Gzip {
    fn next(
        &mut self,
        input: &mut &[u8],
        window: &mut [u8],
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

impl Heatshrink {
    fn next(&mut self, input: &mut &[u8], window: &mut [u8], at: usize) -> Result<usize, Damaged> {
        while self.count < self.head.len() {
            let Some((byte, rest)) = input.split_first() else { return Ok(0) };
            *input = rest;
            self.head[self.count] = *byte;
            self.count += 1;
        }
        let (back, ahead) = self.sizes()?;
        let room = AT_ONCE.min(WINDOW - at);
        let mut count = 0;
        while count < room {
            let here = at + count;
            if let (from, 1..) = self.copy {
                window[here] = window[(here + WINDOW - from) % WINDOW];
                self.copy.1 -= 1;
                count += 1;
                continue;
            }
            while self.held <= 24
                && let Some((byte, rest)) = input.split_first()
            {
                *input = rest;
                self.bits = self.bits << 8 | u32::from(*byte);
                self.held += 8;
            }
            let is_letter = self.held > 0 && self.bits >> (self.held - 1) & 1 == 1;
            if self.held < if is_letter { 9 } else { 1 + back + ahead } {
                break;
            }
            self.take(1);
            if is_letter {
                window[here] = self.take(8) as u8;
                count += 1;
            } else {
                self.copy = (self.take(back) + 1, self.take(ahead) + 1);
            }
        }
        Ok(count)
    }
}
