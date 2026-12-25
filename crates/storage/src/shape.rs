// SPDX-License-Identifier: GPL-3.0-only

//! What the first blocks of a card say about it: which system, and where everything is.

use crate::blocks::{BLOCK, Block};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Fat12,
    Fat16,
    Fat32,
    ExFat,
}

/// Some clusters in a row, or linked by the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Chain {
    /// 0 when there is nothing.
    pub first: u32,
    /// How many. FAT only knows by following the links, so there it can be [`Chain::ALL`].
    pub count: u32,
    /// They are in a row, and the table says nothing about them. Only exFAT does this.
    pub solid: bool,
}

impl Chain {
    pub const NONE: Self = Self { first: 0, count: 0, solid: false };
    pub const ALL: u32 = u32::MAX;

    pub fn linked(first: u32) -> Self {
        Self { first, count: if first == 0 { 0 } else { Self::ALL }, solid: false }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Shape {
    pub system: System,
    /// How many blocks a cluster has, as a power of two.
    pub shift: u32,
    pub table: u32,
    pub table_length: u32,
    /// How many tables are kept the same.
    pub tables: u32,
    /// Where cluster 2, the first, is.
    pub heap: u32,
    pub clusters: u32,
    pub root: Chain,
    /// The root of FAT12 and FAT16 is not made of clusters: its first block, and how many entries it has.
    pub fixed_root: (u32, u32),
    /// Where FAT32 keeps a count of what is free.
    pub count_at: Option<u32>,
    pub serial: u32,
    /// Where exFAT marks the clusters in use.
    pub bitmap: u32,
    pub letters: Chain,
    pub letters_length: u32,
}

pub(crate) fn word(block: &[u8], at: usize) -> u32 {
    u32::from(u16::from_le_bytes([block[at], block[at + 1]]))
}

pub(crate) fn long(block: &[u8], at: usize) -> u32 {
    word(block, at) | word(block, at + 2) << 16
}

pub(crate) fn wide(block: &[u8], at: usize) -> u64 {
    u64::from(long(block, at)) | u64::from(long(block, at + 4)) << 32
}

/// Where the partitions of a card start, when its first block is a table of them.
pub(crate) fn partitions(block: &Block) -> [u32; 4] {
    let signed = word(block, 510) == 0xaa55;
    core::array::from_fn(|n| {
        let entry = &block[446 + 16 * n..][..16];
        if signed && entry[4] != 0 { long(entry, 8) } else { 0 }
    })
}

impl Shape {
    pub fn new(boot: &Block, at: u32) -> Option<Self> {
        if word(boot, 510) != 0xaa55 {
            return None;
        }
        if &boot[3..11] == b"EXFAT   " { Self::exfat(boot, at) } else { Self::fat(boot, at) }
    }

    fn fat(boot: &Block, at: u32) -> Option<Self> {
        let per_cluster = u32::from(boot[13]);
        let reserved = word(boot, 14);
        let tables = u32::from(boot[16]);
        let entries = word(boot, 17);
        let is_ours = matches!(boot[0], 0xeb | 0xe9 | 0xe8)
            && word(boot, 11) == BLOCK as u32
            && per_cluster.is_power_of_two()
            && reserved > 0
            && matches!(tables, 1 | 2)
            && entries.is_multiple_of(16);
        if !is_ours {
            return None;
        }
        let or = |short: u32, at: usize| if short == 0 { long(boot, at) } else { short };
        let table_length = or(word(boot, 22), 36);
        let total = or(word(boot, 19), 32);
        let table = at.checked_add(reserved)?;
        let root = table.checked_add(tables.checked_mul(table_length)?)?;
        let heap = root.checked_add(entries / 16)?;
        let clusters = total.checked_sub(heap - at)? / per_cluster;
        at.checked_add(total)?;
        // By the specification the count alone decides, with these numbers. A small FAT32 breaks that rule, and
        // Linux opens it, so a root without a fixed place decides first.
        let system = match (entries, clusters) {
            (_, 0) => return None,
            (0, _) => System::Fat32,
            (_, 1..4085) => System::Fat12,
            (_, 4085..65525) => System::Fat16,
            _ => return None,
        };
        let is_32 = system == System::Fat32;
        // FAT32 can say that only one of the tables is kept.
        let only = (is_32 && boot[40] & 0x80 != 0).then(|| u32::from(boot[40] & 0xf));
        if table_length == 0 || only.is_some_and(|only| only >= tables) {
            return None;
        }
        Some(Self {
            system,
            shift: per_cluster.trailing_zeros(),
            table: table + only.unwrap_or(0) * table_length,
            table_length,
            tables: if only.is_some() { 1 } else { tables },
            heap,
            clusters,
            root: Chain::linked(if is_32 { long(boot, 44) } else { 0 }),
            fixed_root: (root, entries),
            count_at: (is_32 && word(boot, 48) != 0).then(|| at + word(boot, 48)),
            serial: long(boot, if is_32 { 67 } else { 39 }),
            bitmap: 0,
            letters: Chain::NONE,
            letters_length: 0,
        })
    }

    fn exfat(boot: &Block, at: u32) -> Option<Self> {
        let (shift, clusters) = (u32::from(boot[109]), long(boot, 92));
        // 512 bytes a block, one table, version 1. A table of more clusters than that would not fit on the card.
        if boot[108] != 9 || shift > 16 || boot[110] != 1 || boot[105] != 1 || clusters > u32::MAX / 8 {
            return None;
        }
        let heap = at.checked_add(long(boot, 88))?;
        u32::try_from(u64::from(heap) + (u64::from(clusters) << shift)).ok()?;
        Some(Self {
            system: System::ExFat,
            shift,
            table: at.checked_add(long(boot, 80))?,
            table_length: long(boot, 84),
            tables: 1,
            heap,
            clusters,
            root: Chain::linked(long(boot, 96)),
            fixed_root: (0, 0),
            count_at: None,
            serial: long(boot, 100),
            bitmap: 0,
            letters: Chain::NONE,
            letters_length: 0,
        })
    }

    pub fn is_exfat(&self) -> bool {
        self.system == System::ExFat
    }

    /// The bytes of a cluster.
    pub fn cluster(&self) -> u64 {
        (BLOCK as u64) << self.shift
    }

    /// How many clusters so many bytes need.
    pub fn clusters_for(&self, bytes: u64) -> u32 {
        u32::try_from(bytes.div_ceil(self.cluster())).unwrap_or(u32::MAX)
    }

    /// The first block of a cluster.
    pub fn block_of(&self, cluster: u32) -> u32 {
        self.heap + ((cluster - 2) << self.shift)
    }

    pub fn has(&self, cluster: u32) -> bool {
        (2..self.clusters + 2).contains(&cluster)
    }
}
