// SPDX-License-Identifier: GPL-3.0-only

//! Finds a file on FAT12, FAT16, FAT32 or exFAT and reads it from its start.
//!
//! `crates/storage` does all that a card needs, and what it takes to open one file does not fit in the part of the flash
//! that always stays. This only looks. What a card says is checked where it would lead out of the card or never end.

use oxiflipper_storage::{BLOCK, Block, Blocks, Fault};

/// Why a file could not be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// No card is in the slot, or it stopped answering.
    Gone,
    /// The card says that it could not read, or what it says about its files makes no sense.
    Damaged,
    /// The card has no file system that we know.
    Unknown,
    NotFound,
}

impl From<Fault> for Trouble {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Gone => Self::Gone,
            Fault::Damaged => Self::Damaged,
        }
    }
}

pub struct Disk<B> {
    card: B,
    shape: Shape,
    /// The block that was read last, and its number.
    block: [Block; 1],
    held: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum System {
    Fat12,
    Fat16,
    Fat32,
    ExFat,
}

#[derive(Clone, Copy)]
struct Shape {
    system: System,
    table: u32,
    /// Where cluster 2, the first, is.
    heap: u32,
    clusters: u32,
    /// How many blocks a cluster has, as a power of two.
    shift: u32,
    root: Place,
}

#[derive(Clone, Copy)]
enum Place {
    /// The root of FAT12 and FAT16: its first block, and how many it has.
    Fixed(u32, u32),
    /// The first cluster, and whether the others just follow it.
    Clusters(u32, bool),
}

/// Goes through a folder.
#[derive(Clone, Copy)]
pub struct Folder {
    place: Place,
    /// The entry that comes next, counted from the start of the place, or of the cluster.
    entry: u32,
    /// How many are left before this is no folder but a circle.
    left: u32,
    name: Name,
}

/// A file or a folder.
#[derive(Clone, Copy)]
pub struct Node {
    place: Place,
    pub is_folder: bool,
    /// In bytes.
    pub size: u64,
}

/// What was seen of the entries that make up one name.
#[derive(Clone, Copy, Default)]
struct Name {
    /// How many entries of it are still to come.
    left: u8,
    /// All that was seen is as in the name that somebody looks for.
    fits: bool,
    /// FAT: the sum of the short name that this belongs to. exFAT: how many entries came until now.
    sum: u8,
    /// exFAT: what the entries said until now.
    node: Option<Node>,
}

const ENTRY: usize = 32;
/// As many as a folder of FAT can have. Nobody has that many where we look.
const MOST_ENTRIES: u32 = 0x1_0000;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from(bytes[at]) | u32::from(bytes[at + 1]) << 8
}

fn long(bytes: &[u8], at: usize) -> u32 {
    word(bytes, at) | word(bytes, at + 2) << 16
}

impl Shape {
    fn new(boot: &Block, at: u32) -> Option<Self> {
        if word(boot, 510) != 0xaa55 {
            return None;
        }
        if &boot[3..11] == b"EXFAT   " {
            // 512 bytes a block, and a cluster of up to 32 MB.
            return (boot[108] == 9 && boot[109] <= 16).then_some(Self {
                system: System::ExFat,
                table: at.checked_add(long(boot, 80))?,
                heap: at.checked_add(long(boot, 88))?,
                clusters: long(boot, 92),
                shift: boot[109].into(),
                root: Place::Clusters(long(boot, 96), false),
            });
        }
        let (per_cluster, tables, entries) = (u32::from(boot[13]), u32::from(boot[16]), word(boot, 17));
        if !matches!(boot[0], 0xeb | 0xe9 | 0xe8) || word(boot, 11) != BLOCK as u32 || !per_cluster.is_power_of_two() {
            return None;
        }
        let or = |short: u32, at: usize| if short == 0 { long(boot, at) } else { short };
        let table = at.checked_add(word(boot, 14))?;
        let root = table.checked_add(tables.checked_mul(or(word(boot, 22), 36))?)?;
        let heap = root.checked_add(entries / 16)?;
        let clusters = or(word(boot, 19), 32).checked_sub(heap - at)? / per_cluster;
        let (system, root) = match clusters {
            _ if entries == 0 => (System::Fat32, Place::Clusters(long(boot, 44), false)),
            0..4085 => (System::Fat12, Place::Fixed(root, entries / 16)),
            _ => (System::Fat16, Place::Fixed(root, entries / 16)),
        };
        Some(Self { system, table, heap, clusters, shift: per_cluster.trailing_zeros(), root })
    }

    /// The first block of a cluster.
    fn block_of(&self, cluster: u32) -> Result<u32, Trouble> {
        let number = cluster.checked_sub(2).filter(|number| *number < self.clusters).ok_or(Trouble::Damaged)?;
        let blocks = number.checked_mul(1 << self.shift).ok_or(Trouble::Damaged)?;
        self.heap.checked_add(blocks).ok_or(Trouble::Damaged)
    }
}

impl<B: Blocks> Disk<B> {
    /// Starts the card that is in the slot, and looks for its files.
    pub async fn mount(mut card: B) -> Result<Self, Trouble> {
        card.start().await?;
        // Nothing on a card is read by this one before the next lines replace it.
        let shape = Shape { system: System::Fat32, table: 0, heap: 0, clusters: 0, shift: 0, root: Place::Fixed(0, 0) };
        let mut disk = Self { card, shape, block: [[0; BLOCK]], held: u32::MAX };
        let first = *disk.load(0).await?;
        let mut found = Shape::new(&first, 0);
        for entry in first[446..510].as_chunks::<16>().0 {
            if found.is_none() && word(&first, 510) == 0xaa55 && entry[4] != 0 {
                let at = long(entry, 8);
                found = Shape::new(disk.load(at).await?, at);
            }
        }
        disk.shape = found.ok_or(Trouble::Unknown)?;
        Ok(disk)
    }

    pub const fn root(&self) -> Folder {
        Folder::new(self.shape.root)
    }

    /// The file or the folder at a path from the root of the card.
    pub async fn find(&mut self, path: &str) -> Result<Node, Trouble> {
        self.find_in(self.root(), path).await
    }

    pub async fn find_in(&mut self, mut folder: Folder, path: &str) -> Result<Node, Trouble> {
        let mut names = path.split('/').filter(|name| !name.is_empty()).peekable();
        while let Some(name) = names.next() {
            let node = self.next(&mut folder, Some(name)).await?.ok_or(Trouble::NotFound)?;
            if names.peek().is_none() {
                return Ok(node);
            }
            folder = node.open().ok_or(Trouble::NotFound)?;
        }
        Err(Trouble::NotFound)
    }

    /// The next thing in a folder, or the next one with this name.
    pub async fn next(&mut self, folder: &mut Folder, wanted: Option<&str>) -> Result<Option<Node>, Trouble> {
        while let Some(entry) = self.entry(folder).await? {
            let node = match self.shape.system {
                System::ExFat => folder.name.exfat(&entry, wanted),
                system => folder.name.fat(&entry, wanted, system == System::Fat32),
            };
            if node.is_some() {
                return Ok(node);
            }
        }
        Ok(None)
    }

    /// Reads a file from its start, as much as there is room for. Gives how much that was.
    pub async fn read(&mut self, file: &Node, into: &mut [u8]) -> Result<usize, Trouble> {
        let length = usize::try_from(file.size).unwrap_or(usize::MAX).min(into.len());
        let (Place::Clusters(mut cluster, solid), true) = (file.place, length > 0) else { return Ok(0) };
        let per_cluster = BLOCK << self.shape.shift;
        let mut rest = &mut into[..length];
        loop {
            let (here, later) = rest.split_at_mut(per_cluster.min(rest.len()));
            let block = self.shape.block_of(cluster)?;
            let (whole, end) = here.as_chunks_mut();
            if !whole.is_empty() {
                self.card.read(block, whole).await?;
            }
            if !end.is_empty() {
                let last = self.load(block + whole.len() as u32).await?;
                end.copy_from_slice(&last[..end.len()]);
            }
            if later.is_empty() {
                return Ok(length);
            }
            rest = later;
            cluster = self.after(cluster, solid).await?.ok_or(Trouble::Damaged)?;
        }
    }

    async fn entry(&mut self, folder: &mut Folder) -> Result<Option<[u8; ENTRY]>, Trouble> {
        const PER_BLOCK: u32 = (BLOCK / ENTRY) as u32;
        let Some(left) = folder.left.checked_sub(1) else { return Ok(None) };
        folder.left = left;
        let block = match folder.place {
            Place::Fixed(_, count) if folder.entry / PER_BLOCK >= count => return Ok(None),
            Place::Fixed(first, _) => first + folder.entry / PER_BLOCK,
            Place::Clusters(mut cluster, solid) => {
                if folder.entry == PER_BLOCK << self.shape.shift {
                    let Some(next) = self.after(cluster, solid).await? else { return Ok(None) };
                    (cluster, folder.entry) = (next, 0);
                    folder.place = Place::Clusters(next, solid);
                }
                self.shape.block_of(cluster)? + folder.entry / PER_BLOCK
            }
        };
        let at = folder.entry % PER_BLOCK;
        let entry = self.load(block).await?.as_chunks().0[at as usize];
        folder.entry += 1;
        Ok((entry[0] != 0).then_some(entry))
    }

    /// The cluster that comes after one.
    async fn after(&mut self, cluster: u32, solid: bool) -> Result<Option<u32>, Trouble> {
        if solid {
            return Ok(Some(cluster + 1));
        }
        let (table, system) = (self.shape.table, self.shape.system);
        let next = match system {
            System::Fat12 => {
                let at = cluster + cluster / 2;
                let low = self.load(table + at / BLOCK as u32).await?[at as usize % BLOCK];
                let high = self.load(table + (at + 1) / BLOCK as u32).await?[(at as usize + 1) % BLOCK];
                (u32::from(low) | u32::from(high) << 8) >> (cluster % 2 * 4) & 0xfff
            }
            System::Fat16 => word(self.load(table + cluster / 256).await?, cluster as usize % 256 * 2),
            System::Fat32 | System::ExFat => long(self.load(table + cluster / 128).await?, cluster as usize % 128 * 4),
        };
        let (next, end) = match system {
            System::Fat12 => (next, 0xff7),
            System::Fat16 => (next, 0xfff7),
            System::Fat32 => (next & 0x0fff_ffff, 0x0fff_fff7),
            System::ExFat => (next, 0xffff_fff7),
        };
        Ok((next < end).then_some(next))
    }

    async fn load(&mut self, number: u32) -> Result<&Block, Trouble> {
        if self.held != number {
            if number >= self.card.count() {
                return Err(Trouble::Damaged);
            }
            self.held = u32::MAX;
            self.card.read(number, &mut self.block).await?;
            self.held = number;
        }
        Ok(&self.block[0])
    }
}

impl Folder {
    const fn new(place: Place) -> Self {
        let name = Name { left: 0, fits: false, sum: 0, node: None };
        Self { place, entry: 0, left: MOST_ENTRIES, name }
    }
}

impl Node {
    pub fn open(&self) -> Option<Folder> {
        self.is_folder.then(|| Folder::new(self.place))
    }
}

impl Name {
    /// A long name comes from its end to its start, and then the entry with the short one.
    fn fat(&mut self, entry: &[u8; ENTRY], wanted: Option<&str>, is_32: bool) -> Option<Node> {
        const FOLDER: u8 = 0x10;
        const LABEL: u8 = 0x08;
        const LETTERS: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
        let (first, attributes) = (entry[0], entry[11]);
        if first == 0xe5 {
            *self = Self::default();
            return None;
        }
        if attributes & 0x3f == 0x0f {
            let number = first & 0x1f;
            let is_last = first & 0x40 != 0;
            if is_last {
                *self = Self { left: number, fits: true, sum: entry[13], node: None };
            } else if number == 0 || number + 1 != self.left || entry[13] != self.sum {
                *self = Self::default();
                return None;
            }
            self.left = number;
            let from = usize::from(number.saturating_sub(1)) * LETTERS.len();
            self.fits &= wanted.is_none_or(|wanted| {
                fits(wanted, from, LETTERS.iter().map(|at| word(entry, *at) as u16))
                    && (!is_last || wanted.encode_utf16().count() <= from + LETTERS.len())
            });
            return None;
        }
        let long = core::mem::take(self);
        if attributes & LABEL != 0 || first == b'.' {
            return None;
        }
        let sum = entry[..11].iter().fold(0_u8, |sum, byte| sum.rotate_right(1).wrapping_add(*byte));
        let is_it = match wanted {
            None => true,
            Some(_) if long.left == 1 && long.sum == sum => long.fits,
            Some(wanted) => {
                let part = |bytes: &'_ [u8]| bytes.iter().rposition(|byte| *byte != b' ').map_or(0, |at| at + 1);
                let (name, ending) = (&entry[..part(&entry[..8])], &entry[8..8 + part(&entry[8..11])]);
                let (before, after) = wanted.rsplit_once('.').unwrap_or((wanted, ""));
                before.as_bytes().eq_ignore_ascii_case(name) && after.as_bytes().eq_ignore_ascii_case(ending)
            }
        };
        let size = word(entry, 28) | word(entry, 30) << 16;
        let cluster = word(entry, 26) | if is_32 { word(entry, 20) << 16 } else { 0 };
        is_it.then_some(Node {
            place: Place::Clusters(cluster, false),
            is_folder: attributes & FOLDER != 0,
            size: u64::from(size),
        })
    }

    /// The entry of the file comes first, then where it is, then its name.
    fn exfat(&mut self, entry: &[u8; ENTRY], wanted: Option<&str>) -> Option<Node> {
        const PER_ENTRY: usize = 15;
        const FOLDER: u8 = 0x10;
        match (entry[0], &mut self.node) {
            (0x85, _) => {
                let node = Node { place: Place::Fixed(0, 0), is_folder: entry[4] & FOLDER != 0, size: 0 };
                *self = Self { left: 0, fits: true, sum: 0, node: Some(node) };
                return None;
            }
            (0xc0, Some(node)) => {
                node.place = Place::Clusters(long(entry, 20), entry[1] & 2 != 0);
                node.size = u64::from(long(entry, 24)) | u64::from(long(entry, 28)) << 32;
                self.left = entry[3].div_ceil(PER_ENTRY as u8);
                self.fits = wanted.is_none_or(|wanted| wanted.encode_utf16().count() == usize::from(entry[3]));
                return None;
            }
            (0xc1, Some(_)) if self.left > 0 => {
                let from = usize::from(self.sum) * PER_ENTRY;
                self.fits &= wanted
                    .is_none_or(|wanted| fits(wanted, from, (0..PER_ENTRY).map(|at| word(entry, 2 + at * 2) as u16)));
                self.sum += 1;
                self.left -= 1;
            }
            _ => {
                *self = Self::default();
                return None;
            }
        }
        if self.left > 0 {
            return None;
        }
        let Self { fits, node, .. } = core::mem::take(self);
        node.filter(|_| fits)
    }
}

/// Whether these letters are the ones of the name from here on. Large and small ones are the same, as far as they are
/// of ASCII. What comes after the end of the name does not count.
fn fits(wanted: &str, from: usize, letters: impl Iterator<Item = u16>) -> bool {
    let small = |letter: u16| u8::try_from(letter).map_or(letter, |byte| byte.to_ascii_lowercase().into());
    let mut wanted = wanted.encode_utf16().skip(from);
    letters.into_iter().all(|letter| match wanted.next() {
        Some(expected) => small(expected) == small(letter),
        None => letter == 0 || letter == 0xffff,
    })
}
