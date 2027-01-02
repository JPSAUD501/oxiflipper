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
            // Nothing here goes away before its end.
            Fault::Gone | Fault::Stopped => Self::Gone,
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

/// A name that somebody looks for, in the letters that a card has for it.
struct Wanted {
    letters: [u16; Self::LONGEST],
    count: usize,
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
    pub fn mount(mut card: B) -> Result<Self, Trouble> {
        card.start()?;
        // Nothing on a card is read by this one before the next lines replace it.
        let shape = Shape { system: System::Fat32, table: 0, heap: 0, clusters: 0, shift: 0, root: Place::Fixed(0, 0) };
        let mut disk = Self { card, shape, block: [[0; BLOCK]], held: u32::MAX };
        let first = *disk.load(0)?;
        let mut found = Shape::new(&first, 0);
        for entry in first[446..510].as_chunks::<16>().0 {
            if found.is_none() && word(&first, 510) == 0xaa55 && entry[4] != 0 {
                let at = long(entry, 8);
                found = Shape::new(disk.load(at)?, at);
            }
        }
        disk.shape = found.ok_or(Trouble::Unknown)?;
        Ok(disk)
    }

    pub const fn root(&self) -> Folder {
        Folder::new(self.shape.root)
    }

    /// The file or the folder at a path from the root of the card.
    pub fn find(&mut self, path: &str) -> Result<Node, Trouble> {
        self.find_in(self.root(), path)
    }

    pub fn find_in(&mut self, mut folder: Folder, mut path: &str) -> Result<Node, Trouble> {
        let mut found: Option<Node> = None;
        while !path.is_empty() {
            let end = path.bytes().position(|byte| byte == b'/').unwrap_or(path.len());
            let (name, rest) = path.split_at_checked(end).ok_or(Trouble::NotFound)?;
            path = rest.get(1..).unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            if let Some(node) = found {
                folder = node.open().ok_or(Trouble::NotFound)?;
            }
            let wanted = Wanted::new(name).ok_or(Trouble::NotFound)?;
            found = Some(self.look(&mut folder, Some(&wanted))?.ok_or(Trouble::NotFound)?);
        }
        found.ok_or(Trouble::NotFound)
    }

    /// The next thing in a folder.
    pub fn next(&mut self, folder: &mut Folder) -> Result<Option<Node>, Trouble> {
        self.look(folder, None)
    }

    /// The next thing in a folder, or the next one with this name.
    fn look(&mut self, folder: &mut Folder, wanted: Option<&Wanted>) -> Result<Option<Node>, Trouble> {
        while let Some(entry) = self.entry(folder)? {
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
    pub fn read(&mut self, file: &Node, into: &mut [u8]) -> Result<usize, Trouble> {
        let length = usize::try_from(file.size).unwrap_or(usize::MAX).min(into.len());
        let (Place::Clusters(mut cluster, solid), true) = (file.place, length > 0) else { return Ok(0) };
        let per_cluster = BLOCK << self.shape.shift;
        let mut rest = &mut into[..length];
        loop {
            let (here, later) = rest.split_at_mut(per_cluster.min(rest.len()));
            let block = self.shape.block_of(cluster)?;
            let (whole, end) = here.as_chunks_mut();
            if !whole.is_empty() {
                self.card.read(block, whole)?;
            }
            if !end.is_empty() {
                let last = self.load(block + whole.len() as u32)?;
                end.copy_from_slice(&last[..end.len()]);
            }
            if later.is_empty() {
                return Ok(length);
            }
            rest = later;
            cluster = self.after(cluster, solid)?.ok_or(Trouble::Damaged)?;
        }
    }

    fn entry(&mut self, folder: &mut Folder) -> Result<Option<[u8; ENTRY]>, Trouble> {
        const PER_BLOCK: u32 = (BLOCK / ENTRY) as u32;
        let Some(left) = folder.left.checked_sub(1) else { return Ok(None) };
        folder.left = left;
        let block = match folder.place {
            Place::Fixed(_, count) if folder.entry / PER_BLOCK >= count => return Ok(None),
            Place::Fixed(first, _) => first + folder.entry / PER_BLOCK,
            Place::Clusters(mut cluster, solid) => {
                if folder.entry == PER_BLOCK << self.shape.shift {
                    let Some(next) = self.after(cluster, solid)? else { return Ok(None) };
                    (cluster, folder.entry) = (next, 0);
                    folder.place = Place::Clusters(next, solid);
                }
                self.shape.block_of(cluster)? + folder.entry / PER_BLOCK
            }
        };
        let at = folder.entry % PER_BLOCK;
        let entry = self.load(block)?.as_chunks().0[at as usize];
        folder.entry += 1;
        Ok((entry[0] != 0).then_some(entry))
    }

    /// The cluster that comes after one.
    fn after(&mut self, cluster: u32, solid: bool) -> Result<Option<u32>, Trouble> {
        if solid {
            return Ok(Some(cluster + 1));
        }
        let (table, system) = (self.shape.table, self.shape.system);
        let next = match system {
            System::Fat12 => {
                let at = cluster + cluster / 2;
                let low = self.load(table + at / BLOCK as u32)?[at as usize % BLOCK];
                let high = self.load(table + (at + 1) / BLOCK as u32)?[(at as usize + 1) % BLOCK];
                (u32::from(low) | u32::from(high) << 8) >> (cluster % 2 * 4) & 0xfff
            }
            System::Fat16 => word(self.load(table + cluster / 256)?, cluster as usize % 256 * 2),
            System::Fat32 | System::ExFat => long(self.load(table + cluster / 128)?, cluster as usize % 128 * 4),
        };
        let (next, end) = match system {
            System::Fat12 => (next, 0xff7),
            System::Fat16 => (next, 0xfff7),
            System::Fat32 => (next & 0x0fff_ffff, 0x0fff_fff7),
            System::ExFat => (next, 0xffff_fff7),
        };
        Ok((next < end).then_some(next))
    }

    fn load(&mut self, number: u32) -> Result<&Block, Trouble> {
        if self.held != number {
            if number >= self.card.count() {
                return Err(Trouble::Damaged);
            }
            self.held = u32::MAX;
            self.card.read(number, &mut self.block)?;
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

impl Wanted {
    /// No card has a longer one.
    const LONGEST: usize = 255;

    fn new(name: &str) -> Option<Self> {
        let mut wanted = Self { letters: [0; _], count: 0 };
        for letter in name.encode_utf16() {
            *wanted.letters.get_mut(wanted.count)? = small(letter);
            wanted.count += 1;
        }
        Some(wanted)
    }

    /// Whether an entry has the letters of this from here on, in these places of its own. What comes there after the end of
    /// the name does not count.
    fn goes_on(&self, from: usize, entry: &[u8; ENTRY], places: &[u8]) -> bool {
        places.iter().zip(from..).all(|(place, at)| {
            let letter = word(entry, usize::from(*place)) as u16;
            if at < self.count { self.letters[at] == small(letter) } else { matches!(letter, 0 | 0xffff) }
        })
    }

    /// Whether this is the short name of an entry, which has its ending without the dot, and spaces after both.
    fn is_short(&self, entry: &[u8; ENTRY]) -> bool {
        let wanted = &self.letters[..self.count];
        let (name, ending) = match wanted.iter().rposition(|letter| *letter == u16::from(b'.')) {
            Some(dot) => (&wanted[..dot], &wanted[dot + 1..]),
            None => (wanted, &[][..]),
        };
        let are = |wanted: &[u16], there: &[u8]| {
            let count = there.iter().rposition(|letter| *letter != b' ').map_or(0, |last| last + 1);
            wanted.iter().copied().eq(there[..count].iter().map(|letter| small(u16::from(*letter))))
        };
        are(name, &entry[..8]) && are(ending, &entry[8..11])
    }
}

/// Large and small letters are the same, as far as they are of ASCII.
fn small(letter: u16) -> u16 {
    if matches!(letter, 0x41..=0x5a) { letter + 0x20 } else { letter }
}

impl Name {
    /// A long name comes from its end to its start, and then the entry with the short one.
    fn fat(&mut self, entry: &[u8; ENTRY], wanted: Option<&Wanted>, is_32: bool) -> Option<Node> {
        const FOLDER: u8 = 0x10;
        const LABEL: u8 = 0x08;
        const LETTERS: [u8; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
        let (first, attributes) = (entry[0], entry[11]);
        let before = core::mem::take(self);
        if first == 0xe5 {
            return None;
        }
        if attributes & 0x3f == 0x0f {
            let number = first & 0x1f;
            let is_last = first & 0x40 != 0;
            if !is_last && (number == 0 || number + 1 != before.left || entry[13] != before.sum) {
                return None;
            }
            let from = usize::from(number.saturating_sub(1)) * LETTERS.len();
            let fits = wanted.is_none_or(|wanted| {
                wanted.goes_on(from, entry, &LETTERS) && (!is_last || wanted.count <= from + LETTERS.len())
            });
            *self = Self { left: number, fits: fits && (is_last || before.fits), sum: entry[13], node: None };
            return None;
        }
        if attributes & LABEL != 0 || first == b'.' {
            return None;
        }
        let sum = entry[..11].iter().fold(0_u8, |sum, byte| sum.rotate_right(1).wrapping_add(*byte));
        let is_it = match wanted {
            None => true,
            Some(_) if before.left == 1 && before.sum == sum => before.fits,
            Some(wanted) => wanted.is_short(entry),
        };
        let cluster = word(entry, 26) | if is_32 { word(entry, 20) << 16 } else { 0 };
        is_it.then_some(Node {
            place: Place::Clusters(cluster, false),
            is_folder: attributes & FOLDER != 0,
            size: u64::from(long(entry, 28)),
        })
    }

    /// The entry of the file comes first, then where it is, then its name.
    fn exfat(&mut self, entry: &[u8; ENTRY], wanted: Option<&Wanted>) -> Option<Node> {
        const LETTERS: [u8; 15] = [2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30];
        const FOLDER: u8 = 0x10;
        match (entry[0], &mut self.node) {
            (0x85, _) => {
                let node = Node { place: Place::Fixed(0, 0), is_folder: entry[4] & FOLDER != 0, size: 0 };
                *self = Self { left: 0, fits: true, sum: 0, node: Some(node) };
            }
            (0xc0, Some(node)) => {
                node.place = Place::Clusters(long(entry, 20), entry[1] & 2 != 0);
                node.size = u64::from(long(entry, 24)) | u64::from(long(entry, 28)) << 32;
                self.left = entry[3].div_ceil(LETTERS.len() as u8);
                self.fits = wanted.is_none_or(|wanted| wanted.count == usize::from(entry[3]));
            }
            (0xc1, Some(node)) if self.left > 0 => {
                let from = usize::from(self.sum) * LETTERS.len();
                self.fits &= wanted.is_none_or(|wanted| wanted.goes_on(from, entry, &LETTERS));
                self.sum += 1;
                self.left -= 1;
                if self.left == 0 {
                    let found = self.fits.then_some(*node);
                    *self = Self::default();
                    return found;
                }
            }
            _ => *self = Self::default(),
        }
        None
    }
}
