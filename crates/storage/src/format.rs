// SPDX-License-Identifier: GPL-3.0-only

//! An empty file system for a whole card, the way the SD Association lays it out: one partition, and everything on
//! the bounds of what the card erases as one, which is what keeps a card fast.

use core::ops::Range;

use crate::{
    Error, Storage,
    blocks::{BLOCK, Block, Blocks},
    entry::{BITMAP, CASES, ENTRY},
    names::Table,
    shape::System,
    storage::{COUNT_MARKS, label_entry},
    table::PIECE,
};

/// From here on a card is SDXC, and those have exFAT: 32 GB.
const EXFAT_FROM: u32 = 0x0400_0000;
/// What a large card erases as one: 4 MB.
const LARGE_UNIT: u32 = 8192;
const SMALL_UNIT: u32 = 64;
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

/// Where everything goes, in blocks from the start of the partition.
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
}

impl Layout {
    /// `None` for a card that is too small for anything.
    fn new(blocks: u32) -> Option<Self> {
        let unit = if blocks < 0x4_0000 { SMALL_UNIT } else { LARGE_UNIT };
        let total = blocks.checked_sub(unit).filter(|&total| total >= 256)?;
        let layout = |system, shift| Self::with(system, shift, unit, total);
        match total {
            _ if blocks >= EXFAT_FROM => layout(System::ExFat, 8),
            // The number of clusters is what says which FAT it is, so the size of a cluster follows from it.
            0..0x8000 => (0..=6).filter_map(|shift| layout(System::Fat12, shift)).find(|it| it.clusters < 4085),
            0x8000..0x40_0000 => {
                (2..=6).filter_map(|shift| layout(System::Fat16, shift)).find(|it| (4085..65525).contains(&it.clusters))
            }
            _ => (0..=6).rev().filter_map(|shift| layout(System::Fat32, shift)).find(|it| it.clusters >= 65525),
        }
    }

    fn with(system: System, shift: u32, unit: u32, total: u32) -> Option<Self> {
        // As if all of it were clusters. It is a little more than there will be, so the table is large enough.
        let cells = (total >> shift) + 2;
        let bytes = match system {
            System::Fat12 => cells + cells.div_ceil(2),
            System::Fat16 => cells * 2,
            System::Fat32 | System::ExFat => cells * 4,
        };
        let table_length = bytes.div_ceil(BLOCK as u32);
        let (before, tables, root) = match system {
            System::Fat12 | System::Fat16 => (1, TABLES, ROOT_ENTRIES / 16),
            System::Fat32 => (32, TABLES, 0),
            System::ExFat => (128, 1, 0),
        };
        let after_table = tables * table_length + root;
        let heap = (before + after_table).next_multiple_of(unit.max(1 << shift));
        let clusters = total.checked_sub(heap)? >> shift;
        Some(Self { system, at: unit, total, shift, table: heap - after_table, table_length, heap, clusters })
    }

    fn block_of(&self, cluster: u32) -> u32 {
        self.at + self.heap + ((cluster - 2) << self.shift)
    }

    /// The clusters of the bitmap of exFAT. The large letters come after it, and then the root.
    fn bitmap_clusters(&self) -> u32 {
        self.clusters.div_ceil(8).div_ceil((BLOCK as u32) << self.shift)
    }

    /// The first block of the table of partitions.
    fn partitions(&self) -> Block {
        let mut block = [0; BLOCK];
        let kind = match self.system {
            System::Fat12 => 0x01,
            System::Fat16 if self.total < 0x1_0000 => 0x04,
            System::Fat16 => 0x06,
            System::Fat32 => 0x0c,
            System::ExFat => 0x07,
        };
        // Cylinders are not used, and this is how that is said.
        put(&mut block, 446, &[0, 0xfe, 0xff, 0xff, kind, 0xfe, 0xff, 0xff]);
        put(&mut block, 454, &self.at.to_le_bytes());
        put(&mut block, 458, &self.total.to_le_bytes());
        put(&mut block, 510, &SIGNED);
        block
    }

    fn fat_boot(&self, serial: u32, label: &[u8]) -> Block {
        let mut block = [0; BLOCK];
        let is_32 = self.system == System::Fat32;
        put(&mut block, 0, &[0xeb, if is_32 { 0x58 } else { 0x3c }, 0x90]);
        // Some readers only trust a card that says this.
        put(&mut block, 3, b"MSDOS5.0");
        put(&mut block, 11, &(BLOCK as u16).to_le_bytes());
        put(&mut block, 13, &[1 << self.shift]);
        put(&mut block, 14, &(self.table as u16).to_le_bytes());
        put(&mut block, 16, &[TABLES as u8]);
        put(&mut block, 21, &[0xf8]);
        put(&mut block, 24, &[63, 0, 255, 0]);
        put(&mut block, 28, &self.at.to_le_bytes());
        match u16::try_from(self.total) {
            Ok(total) if !is_32 => put(&mut block, 19, &total.to_le_bytes()),
            _ => put(&mut block, 32, &self.total.to_le_bytes()),
        }
        let more = if is_32 {
            put(&mut block, 36, &self.table_length.to_le_bytes());
            put(&mut block, 44, &2u32.to_le_bytes());
            // The count of what is free, and the copy of this block.
            put(&mut block, 48, &[1, 0, 6, 0]);
            64
        } else {
            put(&mut block, 17, &(ROOT_ENTRIES as u16).to_le_bytes());
            put(&mut block, 22, &(self.table_length as u16).to_le_bytes());
            36
        };
        put(&mut block, more, &[0x80, 0, 0x29]);
        put(&mut block, more + 3, &serial.to_le_bytes());
        put(&mut block, more + 7, label);
        put(
            &mut block,
            more + 18,
            match self.system {
                System::Fat12 => b"FAT12   ",
                System::Fat16 => b"FAT16   ",
                _ => b"FAT32   ",
            },
        );
        put(&mut block, more + 26, &STOPS);
        put(&mut block, 510, &SIGNED);
        block
    }

    fn exfat_boot(&self, serial: u32) -> Block {
        let mut block = [0; BLOCK];
        put(&mut block, 0, &[0xeb, 0x76, 0x90]);
        put(&mut block, 3, b"EXFAT   ");
        put(&mut block, 64, &u64::from(self.at).to_le_bytes());
        put(&mut block, 72, &u64::from(self.total).to_le_bytes());
        let root = 2 + self.bitmap_clusters() + 1;
        for (n, value) in [self.table, self.table_length, self.heap, self.clusters, root, serial].iter().enumerate() {
            put(&mut block, 80 + 4 * n, &value.to_le_bytes());
        }
        // Version 1.0, blocks of 512 bytes, one table, and nobody knows how full it is.
        put(&mut block, 104, &[0, 1, 0, 0, 9, self.shift as u8, 1, 0x80, 0xff]);
        put(&mut block, 120, &STOPS);
        put(&mut block, 510, &SIGNED);
        block
    }

    /// What an empty FAT has in a block, counted from the start of the card. Nearly all are zeros.
    fn fat_block(&self, block: u32, serial: u32, label: Option<&[u8; ENTRY]>) -> Block {
        let mut bytes = [0; BLOCK];
        let is_32 = self.system == System::Fat32;
        let Some(inner) = block.checked_sub(self.at) else {
            return if block == 0 { self.partitions() } else { bytes };
        };
        match inner {
            0 => return self.fat_boot(serial, label.map_or(b"NO NAME    ", |label| &label[..11])),
            // The copy of the first three.
            6..=8 if is_32 => return self.fat_block(block - 6, serial, label),
            1 if is_32 => {
                put(&mut bytes, 0, &COUNT_MARKS.0.to_le_bytes());
                put(&mut bytes, 484, &COUNT_MARKS.1.to_le_bytes());
                put(&mut bytes, 488, &(self.clusters - 1).to_le_bytes());
                put(&mut bytes, 492, &3u32.to_le_bytes());
                put(&mut bytes, 510, &SIGNED);
            }
            2 if is_32 => put(&mut bytes, 510, &SIGNED),
            _ if block == self.fat_root() => {
                if let Some(label) = label {
                    put(&mut bytes, 0, label);
                }
            }
            _ if self.fat_tables().contains(&block) => put(
                &mut bytes,
                0,
                match self.system {
                    System::Fat12 => &[0xf8, 0xff, 0xff],
                    System::Fat16 => &[0xf8, 0xff, 0xff, 0xff],
                    // The root has the first cluster.
                    _ => &[0xf8, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0x0f],
                },
            ),
            _ => {}
        }
        bytes
    }

    /// Where each of them starts.
    fn fat_tables(&self) -> [u32; TABLES as usize] {
        [0, 1].map(|number| self.at + self.table + number * self.table_length)
    }

    fn fat_root(&self) -> u32 {
        let is_32 = self.system == System::Fat32;
        if is_32 { self.block_of(2) } else { self.at + self.table + TABLES * self.table_length }
    }

    /// What the table says at first: about itself, and about the clusters that are in use from the start.
    fn first_cells(&self) -> impl Iterator<Item = u32> + use<> {
        let bitmap = self.bitmap_clusters();
        [0xffff_fff8, u32::MAX].into_iter().chain((0..bitmap + 2).map(move |n| {
            // The bitmap is the only one that can need more than one.
            if n + 1 < bitmap { n + 3 } else { u32::MAX }
        }))
    }
}

fn put(block: &mut [u8], at: usize, bytes: &[u8]) {
    block[at..at + bytes.len()].copy_from_slice(bytes);
}

/// The blocks that are not zeros, in their order: which one comes, and those that are written now.
struct Lay {
    number: u32,
    now: Range<u32>,
}

/// Takes how much is done, in percent.
type Progress<'a> = &'a mut dyn FnMut(u8);

/// A card that is being made ready, from [`Storage::start_format`] on.
pub struct Format {
    layout: Layout,
    serial: u32,
    label: Option<[u8; ENTRY]>,
    /// How many of the blocks that have to be zeros are.
    done: u32,
    /// How many of the others are written.
    laid: u32,
    /// The card is still the one that it began with.
    changes: u32,
}

impl Format {
    /// Where the zeros go, each from a block up to another.
    fn parts(&self) -> [(u32, u32); 3] {
        let layout = &self.layout;
        if layout.system != System::ExFat {
            return [(layout.at, layout.block_of(3)), (0, 0), (0, 0)];
        }
        // Of the clusters of exFAT, only the bitmap and the root have to be zeros.
        let root = layout.bitmap_clusters() + 3;
        [
            (layout.at, layout.at + layout.heap),
            (layout.block_of(2), layout.block_of(2) + layout.clusters.div_ceil(BLOCK as u32 * 8)),
            (layout.block_of(root), layout.block_of(root + 1)),
        ]
    }

    /// The next blocks that become zeros, and how many. `None` when all are.
    fn next(&self, most: u32) -> Option<(u32, u32)> {
        let mut before = self.done;
        for (from, to) in self.parts() {
            if before < to - from {
                return Some((from + before, (to - from - before).min(most)));
            }
            before -= to - from;
        }
        None
    }
}

impl<B: Blocks> Storage<B> {
    /// Deletes everything on the card, and makes it ready for files. The serial is any number that another card is
    /// not likely to have.
    ///
    /// When this is dropped, or the power goes, the card is either ready or has no file system at all. After any error
    /// no card is mounted. With [`Error::BadName`], which is about the label, nothing on it has changed.
    pub async fn format(&mut self, label: &str, serial: u32, progress: Progress<'_>) -> Result<System, Error> {
        let mut format = self.start_format(label, serial).await?;
        loop {
            let (percent, system) = self.go_on_formatting(&mut format).await?;
            progress(percent);
            if let Some(system) = system {
                return Ok(system);
            }
        }
    }

    /// The same as [`Storage::format`] one step at a time, for who has something else to do between them. The steps are
    /// short [in pieces](Storage::in_pieces). Nothing on the card changes yet, but it is no longer mounted. From here to the
    /// last step, calls about files give [`Error::InUse`] and hurt nothing. Whoever gives it up mounts the card again.
    pub async fn start_format(&mut self, label: &str, serial: u32) -> Result<Format, Error> {
        self.forget_card();
        self.card.start().await?;
        let layout = Layout::new(self.card.count()).ok_or(Error::Unknown)?;
        let label = label.trim_end();
        // Before anything is lost.
        let entry = label_entry(layout.system == System::ExFat, label)?;
        let label = (!label.is_empty()).then_some(entry);
        self.is_formatting = true;
        Ok(Format { layout, serial, label, done: 0, laid: 0, changes: self.changes })
    }

    /// Does the next piece, and says how much is done, in percent. With the last one the card is mounted. A piece that was
    /// dropped is done again by the next call. After someone else mounted a card, let go of it or began to format it, it is
    /// [`Error::Changed`], because it can be another one.
    pub async fn go_on_formatting(&mut self, format: &mut Format) -> Result<(u8, Option<System>), Error> {
        if format.changes != self.changes {
            return Err(Error::Changed);
        }
        let result = self.format_step(format).await;
        if !matches!(result, Ok((_, None))) {
            self.is_formatting = false;
        }
        result
    }

    async fn format_step(&mut self, format: &mut Format) -> Result<(u8, Option<System>), Error> {
        let Format { layout, serial, label, laid, .. } = *format;
        if let Some((from, count)) = format.next(if self.in_pieces { PIECE } else { STRIDE }) {
            if format.done == 0 {
                // From here on nobody finds what was there before, and what makes the new one count comes last.
                self.card.zero(0, 1).await?;
            }
            self.card.zero(from, count).await?;
            format.done += count;
            let all: u32 = format.parts().iter().map(|(from, to)| to - from).sum();
            return Ok(((u64::from(format.done) * 99 / u64::from(all)) as u8, None));
        }
        let mut lay = Lay { number: 0, now: laid..laid + LAID };
        if layout.system == System::ExFat {
            self.lay_exfat(&mut lay, &layout, serial, label).await?;
        } else {
            self.lay_fat(&mut lay, &layout, serial, label).await?;
        }
        if laid < lay.number {
            format.laid = lay.now.end;
            return Ok((99, None));
        }
        self.cache.forget();
        Ok((100, Some(self.find_system().await?)))
    }

    async fn put_block(&mut self, lay: &mut Lay, at: u32, make: impl FnOnce(&mut Block)) -> Result<(), Error> {
        let slot = self.cache.blank();
        make(self.cache.change(slot));
        if lay.now.contains(&lay.number) {
            self.cache.store(&mut self.card, slot, at).await?;
        }
        lay.number += 1;
        self.cache.forget();
        Ok(())
    }

    async fn lay_fat(
        &mut self,
        lay: &mut Lay,
        layout: &Layout,
        serial: u32,
        label: Option<[u8; ENTRY]>,
    ) -> Result<(), Error> {
        let at = layout.at;
        let root = label.is_some().then(|| layout.fat_root());
        // The first ones of FAT32, and their copy.
        let others = [at + 7, at + 8, at + 1, at + 2, at + 6].into_iter().filter(|_| layout.system == System::Fat32);
        for number in layout.fat_tables().into_iter().chain(root).chain(others).chain([at, 0]) {
            self.put_block(lay, number, |block| *block = layout.fat_block(number, serial, label.as_ref())).await?;
        }
        Ok(())
    }

    async fn lay_exfat(
        &mut self,
        lay: &mut Lay,
        layout: &Layout,
        serial: u32,
        label: Option<[u8; ENTRY]>,
    ) -> Result<(), Error> {
        let at = layout.at;
        let bitmap = layout.bitmap_clusters();
        let mut cells = layout.first_cells().peekable();
        for block in 0.. {
            if cells.peek().is_none() {
                break;
            }
            self.put_block(lay, at + layout.table + block, |block| {
                for (place, cell) in block.as_chunks_mut().0.iter_mut().zip(&mut cells) {
                    *place = cell.to_le_bytes();
                }
            })
            .await?;
        }
        // The bitmap has a few clusters even on the largest card, so what is in use fits in its first block.
        self.put_block(lay, layout.block_of(2), |block| {
            for cluster in 0..bitmap + 2 {
                block[(cluster / 8) as usize] |= 1 << (cluster % 8);
            }
        })
        .await?;
        let mut letters = Table::new().peekable();
        for block in 0..Table::LENGTH.div_ceil(BLOCK as u32) {
            self.put_block(lay, layout.block_of(2 + bitmap) + block, |block| {
                for (place, letter) in block.as_chunks_mut().0.iter_mut().zip(&mut letters) {
                    *place = letter.to_le_bytes();
                }
            })
            .await?;
        }
        self.put_block(lay, layout.block_of(3 + bitmap), |block| {
            let mut entries = block.as_chunks_mut::<ENTRY>().0.iter_mut();
            // An entry of zeros would be the end of the root, so without a label there is none.
            if let Some(label) = label
                && let Some(entry) = entries.next()
            {
                *entry = label;
            }
            if let Some(entry) = entries.next() {
                entry[0] = BITMAP;
                put(entry, 20, &2u32.to_le_bytes());
                put(entry, 24, &u64::from(layout.clusters.div_ceil(8)).to_le_bytes());
            }
            if let Some(entry) = entries.next() {
                entry[0] = CASES;
                put(entry, 4, &Table::SUM.to_le_bytes());
                put(entry, 20, &(2 + bitmap).to_le_bytes());
                put(entry, 24, &u64::from(Table::LENGTH).to_le_bytes());
            }
        })
        .await?;

        // Twelve blocks, twice. The last of them is the sum of the others, over and over.
        let boot = layout.exfat_boot(serial);
        for copy in [12, 0] {
            let mut sum = 0;
            for number in 0..11 {
                let mut block = if number == 0 { boot } else { [0; BLOCK] };
                if (1..9).contains(&number) {
                    put(&mut block, 510, &SIGNED);
                }
                sum = boot_sum(sum, &block, number == 0);
                // The block that makes it count is the first one, and it comes when all the others are there.
                if number > 0 || copy > 0 {
                    self.put_block(lay, at + copy + number, |place| *place = block).await?;
                }
            }
            self.put_block(lay, at + copy + 11, |block| {
                block.as_chunks_mut().0.fill(sum.to_le_bytes());
            })
            .await?;
        }
        self.put_block(lay, at, |block| *block = boot).await?;
        self.put_block(lay, 0, |block| *block = layout.partitions()).await
    }
}

/// An empty disk of up to 32 GB, block by block, for whoever makes an image of one in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blank {
    layout: Layout,
    serial: u32,
    label: Option<[u8; ENTRY]>,
}

impl Blank {
    /// The smallest disk there is, in blocks.
    pub const LEAST: u32 = SMALL_UNIT + 256;

    /// `label` and `serial` are those of [`Storage::format`]. A size that no such disk has is [`Error::Unknown`].
    pub fn new(count: u32, label: &str, serial: u32) -> Result<Self, Error> {
        let layout = Layout::new(count).filter(|layout| layout.system != System::ExFat).ok_or(Error::Unknown)?;
        let label = label.trim_end();
        let entry = label_entry(false, label)?;
        Ok(Self { layout, serial, label: (!label.is_empty()).then_some(entry) })
    }

    /// How many blocks have to be written. The others may have anything.
    pub fn count(&self) -> u32 {
        let [(from, to), rest] = self.parts();
        to - from + (rest.1 - rest.0) + 1
    }

    /// One of those, by its number: which block of the disk it is, and what is in it. The last one makes the disk count, so
    /// they are written in this order.
    pub fn block(&self, number: u32) -> (u32, Block) {
        let [(from, to), rest] = self.parts();
        let mut blocks = (from..to).chain(rest.0..rest.1);
        let block = blocks.nth(number as usize).unwrap_or(0);
        (block, self.layout.fat_block(block, self.serial, self.label.as_ref()))
    }

    /// Each from a block up to another: the start of the partition, and from the tables to the end of the root.
    fn parts(&self) -> [(u32, u32); 2] {
        let layout = &self.layout;
        let table = layout.at + layout.table;
        [(layout.at, table.min(layout.at + 9)), (table, layout.block_of(3))]
    }
}

/// The state of the card and how full it is change without a new sum, so they are left out.
fn boot_sum(sum: u32, block: &Block, is_first: bool) -> u32 {
    block
        .iter()
        .enumerate()
        .filter(|(at, _)| !is_first || !matches!(at, 106 | 107 | 112))
        .fold(sum, |sum, (_, &byte)| sum.rotate_right(1).wrapping_add(byte.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another system reads which FAT it is from the number of clusters alone, so none may come close to a limit.
    #[test]
    fn every_size_of_card_gets_a_system_that_all_agree_on() {
        for blocks in (1024..0x1_0000).step_by(977).chain((0x1_0000..EXFAT_FROM).step_by(99_991)) {
            let layout = Layout::new(blocks).unwrap_or_else(|| panic!("no layout for {blocks}"));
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
