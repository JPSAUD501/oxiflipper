//! Another reader of the same cards, that shares no code with the crate. It also says everything that is wrong with
//! one: clusters that two files have, that nobody has, tables that differ, sums that do not fit.

use std::collections::{BTreeMap, BTreeSet};

use crate::card::Image;

const HIDDEN: &str = "/OXIFLIP.LOG";

/// Every path of a card, with what the file has. A folder has nothing.
pub type View = BTreeMap<String, Option<Vec<u8>>>;

pub struct Look {
    pub view: View,
    /// How many bytes a cluster has.
    pub cluster: usize,
    /// Clusters that are in use and that no file has.
    pub lost: Vec<u32>,
    /// The copies of the table are the same.
    pub copies_match: bool,
    /// What every system skips: parts of a name without a file, and clusters past the size of one.
    pub leftovers: usize,
    pub label: String,
    /// In how many places of the card each file is.
    pub pieces: BTreeMap<String, usize>,
}

struct Reader<'a> {
    image: &'a Image,
    is_exfat: bool,
    cluster: usize,
    heap: u32,
    clusters: u32,
    table: Vec<u8>,
    bits: u32,
    seen: BTreeSet<u32>,
    /// Those of the last chain.
    pieces: usize,
    look: Look,
    /// What the exFAT card calls the large form of each letter.
    large: Vec<u16>,
    bitmap: Vec<u8>,
}

fn u16_at(bytes: &[u8], at: usize) -> u32 {
    u32::from(bytes[at]) | u32::from(bytes[at + 1]) << 8
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u16_at(bytes, at) | u16_at(bytes, at + 2) << 16
}

fn u64_at(bytes: &[u8], at: usize) -> usize {
    u32_at(bytes, at) as usize | (u32_at(bytes, at + 4) as usize) << 32
}

macro_rules! check {
    ($holds:expr, $($message:tt)*) => { if !$holds { return Err(format!($($message)*)); } };
}

pub fn look(image: &Image) -> Result<Look, String> {
    let mut look = look_at_all(image)?;
    // Anything else with that name is a file like the others.
    if let Some(Some(there)) = look.view.get(HIDDEN) {
        check!(!there.starts_with(b"OXI1"), "a change still waits in the hidden file");
        if there == &[0; 512] {
            look.view.remove(HIDDEN);
        }
    }
    Ok(look)
}

fn look_at_all(image: &Image) -> Result<Look, String> {
    let first = image.get(0);
    let is_boot = |block: &[u8]| &block[3..11] == b"EXFAT   " || (u16_at(block, 11) == 512 && block[13] > 0);
    let at = if is_boot(&first) { 0 } else { u32_at(&first, 454) };
    let boot = image.get(at);
    check!(u16_at(&boot, 510) == 0xaa55 && is_boot(&boot), "no file system");
    let read = |from: u32, count: u32| (from..from + count).flat_map(|n| image.get(n)).collect::<Vec<u8>>();
    let look = Look {
        view: View::new(),
        cluster: 0,
        lost: vec![],
        copies_match: true,
        leftovers: 0,
        label: String::new(),
        pieces: BTreeMap::new(),
    };
    let mut reader = Reader {
        image,
        is_exfat: false,
        cluster: 0,
        heap: 0,
        clusters: 0,
        table: vec![],
        bits: 0,
        seen: BTreeSet::new(),
        pieces: 0,
        look,
        large: vec![],
        bitmap: vec![],
    };
    if &boot[3..11] == b"EXFAT   " {
        reader.is_exfat = true;
        reader.bits = 32;
        reader.cluster = 512 << boot[109];
        reader.look.cluster = reader.cluster;
        reader.heap = at + u32_at(&boot, 88);
        reader.clusters = u32_at(&boot, 92);
        reader.table = read(at + u32_at(&boot, 80), u32_at(&boot, 84));
        let root = reader.chain(u32_at(&boot, 96), None, false)?;
        reader.exfat_folder("", &root, true)?;
        for n in 0..reader.clusters {
            let used = reader.bitmap[n as usize / 8] >> (n % 8) & 1 == 1;
            check!(used || !reader.seen.contains(&(n + 2)), "cluster {} is in use and marked as free", n + 2);
            reader.look.lost.extend((used && !reader.seen.contains(&(n + 2))).then_some(n + 2));
        }
        return Ok(reader.look);
    }
    let (reserved, tables, entries) = (u16_at(&boot, 14), u32::from(boot[16]), u16_at(&boot, 17));
    let length = if u16_at(&boot, 22) > 0 { u16_at(&boot, 22) } else { u32_at(&boot, 36) };
    let total = if u16_at(&boot, 19) > 0 { u16_at(&boot, 19) } else { u32_at(&boot, 32) };
    let root = reserved + tables * length;
    reader.cluster = 512 * usize::from(boot[13]);
    reader.look.cluster = reader.cluster;
    reader.heap = at + root + entries / 16;
    reader.clusters = (total - root - entries / 16) / u32::from(boot[13]);
    reader.bits = if entries == 0 {
        32
    } else if reader.clusters < 4085 {
        12
    } else {
        16
    };
    reader.table = read(at + reserved, length);
    for n in 1..tables {
        reader.look.copies_match &= reader.table == read(at + reserved + n * length, length);
    }
    let root = if entries == 0 { reader.chain(u32_at(&boot, 44), None, false)? } else { read(at + root, entries / 16) };
    reader.fat_folder("", &root, 0, 0)?;
    let used = (2..reader.clusters + 2).filter(|&n| reader.next(n) != 0);
    reader.look.lost = used.filter(|n| !reader.seen.contains(n)).collect();
    if entries == 0 {
        let count = u32_at(&image.get(at + 1), 488);
        let free = (2..reader.clusters + 2).filter(|&n| reader.next(n) == 0).count();
        check!(count == u32::MAX || count as usize == free, "it says that {count} are free, and {free} are");
    }
    Ok(reader.look)
}

impl Reader<'_> {
    fn next(&self, cluster: u32) -> u32 {
        let cluster = cluster as usize;
        match self.bits {
            12 => u16_at(&self.table, cluster * 3 / 2) >> (cluster % 2 * 4) & 0xfff,
            16 => u16_at(&self.table, cluster * 2),
            _ if self.is_exfat => u32_at(&self.table, cluster * 4),
            _ => u32_at(&self.table, cluster * 4) & 0xfff_ffff,
        }
    }

    /// All the bytes of a chain. Its size is known when the card says it, and then the chain has to fit it.
    fn chain(&mut self, first: u32, size: Option<usize>, in_a_row: bool) -> Result<Vec<u8>, String> {
        let end = match self.bits {
            12 => 0xff8,
            16 => 0xfff8,
            _ if self.is_exfat => 0xffff_fff8,
            _ => 0xfff_fff8,
        };
        let needed = size.map(|size| size.div_ceil(self.cluster));
        let (mut bytes, mut cluster, mut count) = (vec![], first, 0);
        self.pieces = usize::from(first != 0);
        if first == 0 {
            check!(needed.unwrap_or(0) == 0, "a file with a size has no clusters");
            return Ok(bytes);
        }
        loop {
            check!((2..self.clusters + 2).contains(&cluster), "cluster {cluster} is not on the card");
            check!(self.seen.insert(cluster), "cluster {cluster} is in two places");
            let blocks = (self.cluster / 512) as u32;
            let block = self.heap + (cluster - 2) * blocks;
            bytes.extend((block..block + blocks).flat_map(|n| self.image.get(n)));
            count += 1;
            if in_a_row {
                if Some(count) == needed {
                    break;
                }
                cluster += 1;
                continue;
            }
            match self.next(cluster) {
                next if next >= end => break,
                next => {
                    self.pieces += usize::from(next != cluster + 1);
                    cluster = next;
                }
            }
        }
        check!(needed.is_none_or(|needed| needed <= count), "{count} clusters, and the size needs {needed:?}");
        self.look.leftovers += needed.map_or(0, |needed| count - needed);
        if let Some(size) = size {
            bytes.truncate(size);
        }
        Ok(bytes)
    }

    fn add(&mut self, path: &str, what: Option<Vec<u8>>) -> Result<(), String> {
        if what.is_some() {
            self.look.pieces.insert(path.into(), self.pieces);
        }
        check!(self.look.view.insert(path.into(), what).is_none(), "{path} is there twice");
        Ok(())
    }

    fn fat_folder(&mut self, path: &str, entries: &[u8], own: u32, above: u32) -> Result<(), String> {
        let mut long: Option<(u8, u8, Vec<u16>)> = None;
        let mut shorts = BTreeSet::new();
        for (n, entry) in entries.as_chunks::<32>().0.iter().enumerate() {
            if entry[0] == 0 {
                check!(entries[n * 32..].iter().all(|&byte| byte == 0), "something after the end of {path}/");
                break;
            }
            if entry[0] == 0xe5 {
                self.look.leftovers += usize::from(long.take().is_some());
                continue;
            }
            let first = u16_at(entry, 26) | u16_at(entry, 20) << 16;
            if entry[11] == 0x0f {
                let part = entry[0] & 0x3f;
                if entry[0] & 0x40 != 0 {
                    check!(long.is_none(), "a long name in another in {path}/");
                    long = Some((part + 1, entry[13], vec![]));
                }
                let (last, sum, letters) = long.as_mut().ok_or("a part of a long name without its start")?;
                check!(part + 1 == *last && *sum == entry[13], "the parts of a long name do not fit in {path}/");
                *last = part;
                let here = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].map(|at| u16_at(entry, at) as u16);
                letters.splice(0..0, here);
                continue;
            }
            if entry[11] & 8 != 0 {
                self.look.label = String::from_utf8_lossy(&entry[..11]).trim_end().into();
                continue;
            }
            if own != 0 && n < 2 {
                let (dots, cluster) = if n == 0 { (".", own) } else { ("..", above) };
                check!(entry.starts_with(dots.as_bytes()) && first == cluster, "{path}/{dots} leads to {first}");
                continue;
            }
            check!(shorts.insert(entry[..11].to_vec()), "a short name is there twice in {path}/");
            let name = match long.take() {
                Some((last, sum, letters)) => {
                    let own = entry[..11].iter().fold(0u8, |sum, byte| sum.rotate_right(1).wrapping_add(*byte));
                    check!(last == 1 && sum == own, "a long name of another file in {path}/");
                    let end = letters.iter().position(|&letter| letter == 0).unwrap_or(letters.len());
                    String::from_utf16_lossy(&letters[..end])
                }
                None => {
                    let part = |bytes: &[u8], small: bool| {
                        let part = String::from_utf8_lossy(bytes).trim_end().to_string();
                        if small { part.to_lowercase() } else { part }
                    };
                    let (stem, ending) =
                        (part(&entry[..8], entry[12] & 8 > 0), part(&entry[8..11], entry[12] & 16 > 0));
                    if ending.is_empty() { stem } else { format!("{stem}.{ending}") }
                }
            };
            let path = format!("{path}/{name}");
            if entry[11] & 0x10 != 0 {
                self.add(&path, None)?;
                let entries = self.chain(first, None, false).map_err(|error| format!("{path}: {error}"))?;
                self.fat_folder(&path, &entries, first, own)?;
            } else {
                let size = u32_at(entry, 28) as usize;
                let bytes = self.chain(first, Some(size), false).map_err(|error| format!("{path}: {error}"))?;
                self.add(&path, Some(bytes))?;
            }
        }
        check!(long.is_none(), "half of a long name in {path}/");
        Ok(())
    }

    fn exfat_folder(&mut self, path: &str, entries: &[u8], is_root: bool) -> Result<(), String> {
        let entries = entries.as_chunks::<32>().0;
        let mut n = 0;
        while n < entries.len() {
            let entry = &entries[n];
            n += 1;
            let (first, size) = (u32_at(entry, 20), u64_at(entry, 24));
            match entry[0] {
                0 => {
                    check!(entries[n..].iter().all(|entry| entry[0] == 0), "something after the end of {path}/");
                    break;
                }
                1..=0x7f => {}
                0x81 if is_root => self.bitmap = self.chain(first, Some(size), false)?,
                0x82 if is_root => {
                    let bytes = self.chain(first, Some(size), false)?;
                    let sum = bytes.iter().fold(0u32, |sum, byte| sum.rotate_right(1).wrapping_add(u32::from(*byte)));
                    check!(sum == u32_at(entry, 4), "the sum of the large letters is wrong");
                    let mut words = bytes.as_chunks().0.iter().copied().map(u16::from_le_bytes);
                    while let Some(word) = words.next() {
                        if word == 0xffff && self.large.len() < 0xffff {
                            let skipped = words.next().ok_or("the large letters end too early")?;
                            let next = self.large.len();
                            self.large.extend((next..next + usize::from(skipped)).map(|letter| letter as u16));
                        } else {
                            self.large.push(word);
                        }
                    }
                }
                0x83 if is_root => {
                    let letters: Vec<u16> = entry[2..].chunks(2).map(|pair| u16_at(pair, 0) as u16).collect();
                    self.look.label = String::from_utf16_lossy(&letters[..entry[1].into()]);
                }
                0x85 => {
                    let count = usize::from(entry[1]);
                    let set = entries.get(n - 1..n + count).ok_or("a file goes past the end of its folder")?;
                    n += count;
                    let bytes = set.concat();
                    let sum = bytes.iter().enumerate().filter(|(at, _)| !(2..4).contains(at));
                    let sum = sum.fold(0u16, |sum, (_, byte)| sum.rotate_right(1).wrapping_add(u16::from(*byte)));
                    check!(u32::from(sum) == u16_at(entry, 2), "the sum of a file in {path}/ is wrong");
                    let stream = &set[1];
                    check!(stream[0] == 0xc0 && set[2..].iter().all(|entry| entry[0] == 0xc1), "a file without a name");
                    let letters = set[2..].iter().flat_map(|entry| entry[2..].chunks(2).map(|it| u16_at(it, 0) as u16));
                    let name: Vec<u16> = letters.take(stream[3].into()).collect();
                    let hash = name.iter().flat_map(|&letter| {
                        self.large.get(usize::from(letter)).copied().unwrap_or(letter).to_le_bytes()
                    });
                    let hash = hash.fold(0u16, |sum, byte| sum.rotate_right(1).wrapping_add(u16::from(byte)));
                    let path = format!("{path}/{}", String::from_utf16_lossy(&name));
                    check!(u32::from(hash) == u16_at(stream, 4), "the sum of the name {path} is wrong");
                    let (valid, first, size) = (u64_at(stream, 8), u32_at(stream, 20), u64_at(stream, 24));
                    check!(valid <= size, "{path} has more than its size");
                    let in_a_row = stream[1] & 2 != 0;
                    let whole = self.chain(first, Some(size), in_a_row).map_err(|error| format!("{path}: {error}"))?;
                    if entry[4] & 0x10 != 0 {
                        self.add(&path, None)?;
                        self.exfat_folder(&path, &whole, false)?;
                    } else {
                        let mut bytes = whole;
                        bytes[valid..].fill(0);
                        self.add(&path, Some(bytes))?;
                    }
                }
                0xc0 | 0xc1 => self.look.leftovers += 1,
                other => return Err(format!("an entry of kind {other:#x} in {path}/")),
            }
        }
        Ok(())
    }
}
