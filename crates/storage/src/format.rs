// SPDX-License-Identifier: GPL-3.0-only

//! An empty file system for a whole card, the way the SD Association lays it out: one partition, and everything on
//! the bounds of what the card erases as one, which is what keeps a card fast.
//!
//! Nearly all of it is zeros. The few blocks that are not have a number each, in the order in which they are written, and
//! [`Layout::fill`] makes any of them from that alone. So there is nothing to keep between two steps but how far it is.

use crate::{
    Error,
    blocks::{BLOCK, Block, Blocks},
    folder::{BITMAP, CASES, ENTRY, Raw, label_entry},
    names::Table,
    numbers::{put_long, put_word},
    table::PIECE,
    volume::{COUNT_MARKS, System, Volume},
};

/// What a large card erases as one: 4 MB.
const LARGE_UNIT: u32 = 8192;
const SMALL_UNIT: u32 = 64;
/// From here on a card is SDXC, and those have exFAT: 32 GB.
const EXFAT_FROM: u32 = 0x0400_0000;
/// How many blocks become zeros before the progress moves on, when nobody else waits for the card.
const STRIDE: u32 = 2048;
/// How many of the others are written in one step.
const LAID: u32 = 6;
const TABLES: u32 = 2;
/// How many entries the root of FAT12 and FAT16 has.
const ROOT_ENTRIES: u32 = 512;
const SIGNED: [u8; 2] = [0x55, 0xaa];
/// Where the boot code of a card would be. This one has none, and stops there.
const STOPS: [u8; 2] = [0xf4, 0xeb];
/// How the first block of a FAT begins, with what depends on the card left out. Some readers only trust one that says it is
/// of MS-DOS.
const FAT_BOOT: [u8; 28] = *b"\xeb\x3c\x90MSDOS5.0\x00\x02\x00\x00\x00\x02\x00\x02\x00\x00\xf8\x00\x00\x3f\x00\xff\x00";
/// What the table of a FAT says about itself, and about the root of FAT32, which has the first cluster.
const FIRST_CELLS: [&[u8]; 3] = [
    &[0xf8, 0xff, 0xff],
    &[0xf8, 0xff, 0xff, 0xff],
    &[0xf8, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0x0f],
];
/// The blocks of the large letters of exFAT.
const LETTERS: u32 = Table::LENGTH.div_ceil(BLOCK as u32);

/// Where everything goes, in blocks from the start of the partition, and what the card is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    system: System,
    /// Where the partition starts on the card, and how long it is.
    at: u32,
    total: u32,
    shift: u32,
    table: u32,
    table_length: u32,
    heap: u32,
    clusters: u32,
    serial: u32,
    /// All zeros for a card without a name.
    label: Raw,
}

impl Layout {
    /// [`Error::Unknown`] is for a card that is too small for anything.
    fn new(blocks: u32, label: &str, serial: u32) -> Result<Self, Error> {
        let unit = if blocks < 0x4_0000 { SMALL_UNIT } else { LARGE_UNIT };
        let total = blocks.checked_sub(unit).filter(|&total| total >= 256).ok_or(Error::Unknown)?;
        // The number of clusters is what says which FAT it is, so the size of a cluster follows from it.
        let (system, first, least, most) = match total {
            _ if blocks >= EXFAT_FROM => (System::ExFat, 8, 0, u32::MAX),
            0..0x8000 => (System::Fat12, 0, 0, 4084),
            0x8000..0x40_0000 => (System::Fat16, 2, 4085, 65524),
            _ => (System::Fat32, 6, 65525, u32::MAX),
        };
        let mut layout = Self {
            system,
            at: unit,
            total,
            shift: first,
            table: 0,
            table_length: 0,
            heap: 0,
            clusters: 0,
            serial,
            label: [0; ENTRY],
        };
        while !(layout.fits() && (least..=most).contains(&layout.clusters)) {
            // FAT32 wants the largest clusters that it can have, and the others the smallest.
            layout.shift = if system == System::Fat32 { layout.shift.wrapping_sub(1) } else { layout.shift + 1 };
            if layout.shift > 6 {
                return Err(Error::Unknown);
            }
        }
        let label = label.trim_end_matches(' ');
        // Before anything is lost.
        let entry = label_entry(system == System::ExFat, label)?;
        if !label.is_empty() {
            layout.label = entry;
        }
        Ok(layout)
    }

    /// Puts everything in its place for clusters of this size. False when the card has no room for that.
    fn fits(&mut self) -> bool {
        // As if all of it were clusters. It is a little more than there will be, so the table is large enough.
        let cells = (self.total >> self.shift) + 2;
        let (bytes, before, tables, root) = match self.system {
            System::Fat12 => (cells + cells.div_ceil(2), 1, TABLES, ROOT_ENTRIES / 16),
            System::Fat16 => (cells * 2, 1, TABLES, ROOT_ENTRIES / 16),
            System::Fat32 => (cells * 4, 32, TABLES, 0),
            System::ExFat => (cells * 4, 128, 1, 0),
        };
        self.table_length = bytes.div_ceil(BLOCK as u32);
        let after_table = tables * self.table_length + root;
        // Both are powers of two.
        let bound = self.at.max(1 << self.shift) - 1;
        self.heap = (before + after_table + bound) & !bound;
        self.table = self.heap - after_table;
        self.clusters = self.total.saturating_sub(self.heap) >> self.shift;
        self.total >= self.heap
    }

    fn block_of(&self, cluster: u32) -> u32 {
        self.at + self.heap + ((cluster - 2) << self.shift)
    }

    /// The clusters of the bitmap of exFAT. The large letters come after it, and then the root.
    fn bitmap_clusters(&self) -> u32 {
        self.clusters.div_ceil(8).div_ceil((BLOCK as u32) << self.shift)
    }

    /// Makes one of the blocks that are not zeros, and says where on the card it goes. They are in the order in which they are
    /// written: what makes the disk count comes last. `None` is after that one.
    fn fill(&self, step: u32, into: &mut Block) -> Option<u32> {
        into.fill(0);
        let inside = if self.system == System::ExFat { self.fill_exfat(step, into) } else { self.fill_fat(step, into) };
        match inside {
            Ok(block) => Some(self.at + block),
            Err(0) => {
                self.partitions(into);
                Some(0)
            }
            Err(_) => None,
        }
    }

    /// The same inside of the partition. An error is how many steps it is after the last one there.
    fn fill_fat(&self, step: u32, into: &mut Block) -> Result<u32, u32> {
        let is_32 = self.system == System::Fat32;
        let after_tables = self.table + TABLES * self.table_length;
        let Some(step) = step.checked_sub(TABLES) else {
            put(into, 0, FIRST_CELLS[self.system as usize]);
            return Ok(self.table + step * self.table_length);
        };
        let has_label = self.label[0] != 0;
        if has_label && step == 0 {
            put(into, 0, &self.label);
            return Ok(if is_32 { self.heap } else { after_tables });
        }
        let step = step - u32::from(has_label);
        // FAT32 has three of them, and a copy.
        let order: &[u8] = if is_32 { &[7, 8, 1, 2, 6, 0] } else { &[0] };
        let &block = order.get(step as usize).ok_or_else(|| step - order.len() as u32)?;
        put(into, 510, &SIGNED);
        match block % 6 {
            0 => self.fat_boot(into),
            1 => {
                put_long(into, 0, COUNT_MARKS.0);
                put_long(into, 484, COUNT_MARKS.1);
                put_long(into, 488, self.clusters - 1);
                put_long(into, 492, 3);
            }
            _ => {}
        }
        Ok(block.into())
    }

    fn fat_boot(&self, into: &mut Block) {
        put(into, 0, &FAT_BOOT);
        into[13] = 1 << self.shift;
        put_word(into, 14, self.table);
        put_long(into, 28, self.at);
        let is_32 = self.system == System::Fat32;
        if self.total < 0x1_0000 && !is_32 {
            put_word(into, 19, self.total);
        } else {
            put_long(into, 32, self.total);
        }
        let more = if is_32 {
            into[1] = 0x58;
            put_word(into, 17, 0);
            put_long(into, 36, self.table_length);
            put_long(into, 44, 2);
            // The count of what is free, and the copy of this block.
            put(into, 48, &[1, 0, 6, 0]);
            64
        } else {
            put_word(into, 22, self.table_length);
            36
        };
        put(into, more, &[0x80, 0, 0x29]);
        put(into, more + 3, &self.serial.to_le_bytes());
        put(into, more + 7, b"NO NAME    FAT12   ");
        if self.label[0] != 0 {
            put(into, more + 7, &self.label[..11]);
        }
        // FAT12, FAT16 and FAT32.
        put(into, more + 21, [b"12", b"16", b"32"][self.system as usize % 3]);
        put(into, more + 26, &STOPS);
    }

    fn fill_exfat(&self, step: u32, into: &mut Block) -> Result<u32, u32> {
        let bitmap = self.bitmap_clusters();
        // The table says something about itself, and then about the bitmap, the letters and the root.
        let cells = 2 + bitmap + 2;
        let tables = cells.div_ceil(BLOCK as u32 / 4);
        let Some(step) = step.checked_sub(tables) else {
            for (place, cell) in into.as_chunks_mut().0.iter_mut().zip(step * (BLOCK as u32 / 4)..cells) {
                // The bitmap is the only one that can need more than one cluster.
                let next = match cell {
                    0 => 0xffff_fff8,
                    _ if cell >= 2 && cell + 1 < 2 + bitmap => cell + 1,
                    _ => u32::MAX,
                };
                *place = next.to_le_bytes();
            }
            return Ok(self.table + step);
        };
        const ROOT: u32 = 1 + LETTERS;
        match step {
            0 => {
                // The bitmap has a few clusters even on the largest card, so what is in use fits in its first block.
                for cluster in 0..bitmap + 2 {
                    into[(cluster / 8) as usize] |= 1 << (cluster % 8);
                }
                Ok(self.heap)
            }
            1..ROOT => {
                let letters = Table::new().skip(((step - 1) * (BLOCK as u32 / 2)) as usize);
                for (place, letter) in into.as_chunks_mut().0.iter_mut().zip(letters) {
                    *place = letter.to_le_bytes();
                }
                Ok(self.heap + (bitmap << self.shift) + step - 1)
            }
            ROOT => {
                // An entry of zeros would be the end of the root, so without a label there is none.
                let at = if self.label[0] != 0 { ENTRY } else { 0 };
                put(into, 0, &self.label);
                into[at] = BITMAP;
                put(into, at + 20, &2_u32.to_le_bytes());
                put(into, at + 24, &self.clusters.div_ceil(8).to_le_bytes());
                let at = at + ENTRY;
                into[at] = CASES;
                put(into, at + 4, &Table::SUM.to_le_bytes());
                put(into, at + 20, &(2 + bitmap).to_le_bytes());
                put(into, at + 24, &Table::LENGTH.to_le_bytes());
                Ok(self.heap + ((bitmap + 1) << self.shift))
            }
            _ => {
                // Twelve blocks, twice. The one that makes it count is the first, and it comes when all the others are there.
                let step = step - ROOT - 1;
                let (number, block) = match step {
                    0..12 => (step, 12 + step),
                    12..23 => (step - 11, step - 11),
                    23 => (0, 0),
                    _ => return Err(step - 24),
                };
                self.exfat_boot(number, into);
                Ok(block)
            }
        }
    }

    /// One of the twelve. The last of them is the sum of the others, over and over.
    fn exfat_boot(&self, number: u32, into: &mut Block) {
        into.fill(0);
        match number {
            0 => {
                put(into, 0, b"\xeb\x76\x90EXFAT   ");
                put_long(into, 64, self.at);
                put_long(into, 72, self.total);
                put_long(into, 80, self.table);
                put_long(into, 84, self.table_length);
                put_long(into, 88, self.heap);
                put_long(into, 92, self.clusters);
                put_long(into, 96, 2 + self.bitmap_clusters() + 1);
                put_long(into, 100, self.serial);
                // Version 1.0, blocks of 512 bytes, one table, and nobody knows how full it is.
                put(into, 104, &[0, 1, 0, 0, 9, self.shift as u8, 1, 0x80, 0xff]);
                put(into, 120, &STOPS);
                put(into, 510, &SIGNED);
            }
            1..9 => put(into, 510, &SIGNED),
            11 => {
                let mut sum = 0_u32;
                for other in 0..11 {
                    self.exfat_boot(other, into);
                    for (at, byte) in into.iter().enumerate() {
                        // The state of the card and how full it is change without a new sum, so they are left out.
                        if other > 0 || !matches!(at, 106 | 107 | 112) {
                            sum = sum.rotate_right(1).wrapping_add((*byte).into());
                        }
                    }
                }
                into.as_chunks_mut().0.fill(sum.to_le_bytes());
            }
            _ => {}
        }
    }

    /// The first block of the table of partitions.
    fn partitions(&self, into: &mut Block) {
        let is_small = self.system == System::Fat16 && self.total < 0x1_0000;
        let kind = if is_small { 0x04 } else { [0x01, 0x06, 0x0c, 0x07][self.system as usize] };
        // Cylinders are not used, and this is how that is said.
        put(into, 446, &[0, 0xfe, 0xff, 0xff, kind, 0xfe, 0xff, 0xff]);
        put_long(into, 454, self.at);
        put_long(into, 458, self.total);
        put(into, 510, &SIGNED);
    }
}

/// A card that is being made ready, from [`Act::StartFormat`](crate::Act::StartFormat) on.
pub struct Format {
    layout: Option<Layout>,
    /// How many of the blocks that have to be zeros are.
    done: u32,
    /// How many of the others are written.
    laid: u32,
    /// The card is still the one that it began with.
    changes: u32,
    percent: u8,
}

impl Format {
    /// For a place that gets one.
    pub const NOTHING: Self = Self { layout: None, done: 0, laid: 0, changes: 0, percent: 0 };

    /// How much is done. With 100 the card is mounted.
    pub const fn percent(&self) -> u8 {
        self.percent
    }
}

impl<B: Blocks> Volume<B> {
    pub(crate) fn start_format(&mut self, label: &str, serial: u32, format: &mut Format) -> Option<()> {
        if self.s.held != 0 {
            return self.no(Error::InUse);
        }
        self.forget();
        let started = self.card.start();
        self.did(started)?;
        if self.card.is_locked() {
            return self.no(Error::Locked);
        }
        match Layout::new(self.card.count(), label, serial) {
            Ok(layout) => *format = Format { layout: Some(layout), changes: self.changes, ..Format::NOTHING },
            Err(error) => return self.no(error),
        }
        self.is_formatting = true;
        Some(())
    }

    pub(crate) fn go_on_formatting(&mut self, format: &mut Format) -> Option<()> {
        let Some(layout) = format.layout.as_ref().filter(|_| format.changes == self.changes) else {
            return self.no(Error::Changed);
        };
        let done = self.format_step(layout, &mut format.done, &mut format.laid);
        match done {
            Some(percent) => format.percent = percent,
            None if self.error == Error::Unfinished => return None,
            None => {}
        }
        self.is_formatting = done.is_some_and(|percent| percent < 100);
        done.map(drop)
    }

    fn format_step(&mut self, layout: &Layout, done: &mut u32, laid: &mut u32) -> Option<u8> {
        let most = if B::IS_SHARED && self.in_pieces { PIECE } else { STRIDE };
        // Where the zeros go, each from a block up to another. Of the clusters of exFAT, only the bitmap and the root have to
        // be zeros.
        let (bitmap, root) = (layout.at + layout.heap, layout.block_of(layout.bitmap_clusters() + 3));
        let parts = match layout.system {
            System::ExFat => [
                (layout.at, bitmap),
                (bitmap, bitmap + layout.clusters.div_ceil(BLOCK as u32 * 8)),
                (root, root + (1 << layout.shift)),
            ],
            _ => [(layout.at, layout.block_of(3)), (0, 0), (0, 0)],
        };
        let all: u32 = parts.iter().map(|(from, to)| to - from).sum();
        let mut before = *done;
        for (from, to) in parts {
            if before < to - from {
                if *done == 0 {
                    // From here on nobody finds what was there before, and what makes the new one count comes last.
                    self.zero(0, 1)?;
                }
                let count = most.min(to - from - before);
                self.zero(from + before, count)?;
                *done += count;
                return Some((*done * 99 / all) as u8);
            }
            before -= to - from;
        }
        self.drop_blocks(0, u32::MAX);
        for _ in 0..LAID {
            let Some(block) = layout.fill(*laid, &mut self.blocks[0]) else {
                self.mount()?;
                return Some(100);
            };
            let written = self.card.write(block, core::slice::from_ref(&self.blocks[0]));
            self.did(written)?;
            *laid += 1;
        }
        Some(99)
    }
}

fn put(into: &mut Block, at: usize, bytes: &[u8]) {
    into[at..at + bytes.len()].copy_from_slice(bytes);
}

/// An empty disk of up to 32 GB, for whoever makes an image of one in a file that has nothing but zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blank(Layout);

impl Blank {
    /// The smallest disk there is, in blocks.
    pub const LEAST: u32 = SMALL_UNIT + 256;

    /// `label` and `serial` are those of [`Act::StartFormat`](crate::Act::StartFormat). A size that no such disk has is
    /// [`Error::Unknown`].
    pub fn new(count: u32, label: &str, serial: u32) -> Result<Self, Error> {
        if count >= EXFAT_FROM { Err(Error::Unknown) } else { Layout::new(count, label, serial).map(Self) }
    }

    /// The few blocks that are not zeros: which one of the disk each is, and what is in it. The last one makes the disk
    /// count, so they are written in this order.
    pub fn blocks(&self) -> impl Iterator<Item = (u32, Block)> {
        (0..).map_while(|step| {
            let mut block = [0; BLOCK];
            self.0.fill(step, &mut block).map(|number| (number, block))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another system reads which FAT it is from the number of clusters alone, so none may come close to a limit.
    #[test]
    fn every_size_of_card_gets_a_system_that_all_agree_on() {
        for blocks in (1024..0x1_0000).step_by(977).chain((0x1_0000..EXFAT_FROM).step_by(99_991)) {
            let layout = Layout::new(blocks, "", 1).unwrap_or_else(|_| panic!("no layout for {blocks}"));
            let fits = match layout.system {
                System::Fat12 => layout.clusters < 4085,
                System::Fat16 => (4085..65525).contains(&layout.clusters),
                System::Fat32 => layout.clusters >= 65525,
                System::ExFat => false,
            };
            assert!(fits, "{blocks}: {layout:?}");
        }
    }
}
