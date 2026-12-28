// SPDX-License-Identifier: GPL-3.0-only

//! Finding a file in its folder, and changing what the folder has.

use crate::{
    Error, Storage,
    blocks::Blocks,
    entry::{
        CARD_LABEL, ENTRY, ERASED, FILE, Found, IN_USE, LABEL, LETTERS, LONG_NAME, NewSet, PER_BLOCK, PER_LETTERS,
        PER_LONG, Raw, STREAM, Span, asleep, long_letters, raw, set_sum, short_letters, short_sum,
    },
    names::{LONGEST_NAME, NUMBERED, Name, PLAN, Short, upper},
    shape::{Chain, Shape, word},
    storage::Spare,
    table::{Link, Loose, PIECE},
};

/// The most entries that a folder of FAT has. The one of exFAT is larger than any card needs.
const MOST: u32 = 65_536;
const MOST_EXFAT: u32 = 8_388_608;

/// A folder, as its clusters.
#[derive(Clone, Copy)]
pub(crate) struct Folder {
    pub chain: Chain,
    /// Its own entries in the folder above, which on exFAT know its size. The root has none.
    pub home: Option<Span>,
    is_root: bool,
}

/// A place in a folder that moves on entry by entry.
pub(crate) struct Walk {
    folder: Folder,
    /// The entry that comes next.
    pub index: u32,
    /// The cluster of the entry before it.
    cluster: u32,
}

/// What a look through a folder is for, besides what it finds.
struct Room {
    /// So many free entries in a row are needed.
    needed: usize,
    span: Span,
    /// The short name to give, and which of its numbers are taken.
    short: Short,
    taken: u8,
    /// The last free entry was the first that nobody ever used, so all after it are free too.
    at_end: bool,
}

impl Room {
    fn new(needed: usize, short: Short) -> Self {
        Self { needed, span: Span::default(), short, taken: 0, at_end: false }
    }

    fn is_enough(&self) -> bool {
        self.span.len() >= self.needed
    }

    fn free(&mut self, block: u32, at: usize) {
        if !self.is_enough() {
            self.span.push(block, at);
        }
    }

    fn used(&mut self) {
        if !self.is_enough() {
            self.span = Span::default();
        }
    }

    fn short(&mut self, letters: &[u8]) {
        for number in 0..NUMBERED {
            if self.short.numbered(number.into()) == letters[..11] {
                self.taken |= 1 << number;
            }
        }
    }
}

/// Entries of one file that were read so far.
struct Gathered {
    index: u32,
    span: Span,
    head: Raw,
    stream: Raw,
    /// How many are still to come, and the sum: of the short name on FAT, of the set until here on exFAT.
    left: u8,
    sum: u16,
    letters: usize,
}

impl Folder {
    pub fn root(shape: &Shape) -> Self {
        Self { chain: shape.root, home: None, is_root: true }
    }

    pub fn of(found: &Found, shape: &Shape) -> Result<Self, Error> {
        let chain = found.chain(shape)?;
        // On FAT it has a cluster from the start, with the way back in it.
        if chain.count == 0 && !shape.is_exfat() {
            return Err(Error::Corrupt);
        }
        Ok(Self { chain, home: Some(found.span), is_root: false })
    }

    fn is_fixed(&self, shape: &Shape) -> bool {
        self.is_root && shape.fixed_root.1 > 0
    }
}

impl<B: Blocks> Storage<B> {
    /// Starts at the entry with this number.
    pub(crate) async fn walk(&mut self, shape: &Shape, folder: Folder, index: u32) -> Result<Walk, Error> {
        let mut cluster = folder.chain.first;
        if !folder.is_fixed(shape) {
            for number in 0..index.saturating_sub(1) / (PER_BLOCK << shape.shift) {
                match self.after(shape, folder.chain, cluster, number).await? {
                    Some(next) => cluster = next,
                    None => return Ok(Walk { folder, index: u32::MAX, cluster: 0 }),
                }
            }
        }
        Ok(Walk { folder, index, cluster })
    }

    /// The block and the place of the next entry. `None` at the end of the folder, which can grow from there.
    pub(crate) async fn step(&mut self, shape: &Shape, walk: &mut Walk) -> Result<Option<(u32, usize)>, Error> {
        let index = walk.index;
        let at = (index % PER_BLOCK) as usize * ENTRY;
        let block = if walk.folder.is_fixed(shape) {
            let (first, entries) = shape.fixed_root;
            if index >= entries {
                return Ok(None);
            }
            first + index / PER_BLOCK
        } else {
            let per_cluster = PER_BLOCK << shape.shift;
            if index >= if shape.is_exfat() { MOST_EXFAT } else { MOST } || walk.cluster == 0 {
                return Ok(None);
            }
            if index > 0 && index.is_multiple_of(per_cluster) {
                match self.after(shape, walk.folder.chain, walk.cluster, index / per_cluster - 1).await? {
                    Some(cluster) => walk.cluster = cluster,
                    None => return Ok(None),
                }
            }
            if !shape.has(walk.cluster) {
                return Err(Error::Corrupt);
            }
            shape.block_of(walk.cluster) + index % per_cluster / PER_BLOCK
        };
        walk.index += 1;
        Ok(Some((block, at)))
    }

    /// The next file or folder. Its name is in `self.name`.
    pub(crate) async fn next(&mut self, shape: &Shape, walk: &mut Walk) -> Result<Option<Found>, Error> {
        self.next_with(shape, walk, None).await
    }

    async fn next_with(
        &mut self,
        shape: &Shape,
        walk: &mut Walk,
        mut room: Option<&mut Room>,
    ) -> Result<Option<Found>, Error> {
        let mut set: Option<Gathered> = None;
        loop {
            let index = walk.index;
            let Some((block, at)) = self.step(shape, walk).await? else { return Ok(None) };
            let slot = self.cache.load(&mut self.card, block).await?;
            let entry = raw(self.cache.get(slot), at);
            let is_free = if shape.is_exfat() { entry[0] & 0x80 == 0 } else { matches!(entry[0], 0 | ERASED) };
            if let Some(room) = room.as_mut() {
                if is_free {
                    room.free(block, at)
                } else {
                    room.used()
                }
                room.at_end = entry[0] == 0;
            }
            if entry[0] == 0 {
                // Nothing in use comes after this one.
                walk.index = index;
                return Ok(None);
            }
            if is_free {
                set = None;
                continue;
            }
            let found = if shape.is_exfat() {
                self.gather_exfat(&mut set, index, &entry, (block, at))
            } else {
                if let Some(room) = room.as_mut().filter(|_| entry[11] & LABEL == 0) {
                    room.short(&entry);
                }
                self.gather_fat(&mut set, index, &entry, (block, at))
            };
            if let Some(found) = found {
                // The hidden file is ours, and nobody is to see it, much less to delete it.
                let is_ours = self.note.is_ok() && walk.folder.is_root;
                if !is_ours || !Name(&self.name[..found.letters.into()]).is(PLAN) {
                    return Ok(Some(found));
                }
            }
        }
    }

    fn gather_fat(
        &mut self,
        set: &mut Option<Gathered>,
        index: u32,
        entry: &Raw,
        place: (u32, usize),
    ) -> Option<Found> {
        if entry[11] & 0x3f == LONG_NAME {
            let part = entry[0] & 0x3f;
            let sum = u16::from(entry[13]);
            if entry[0] & 0x40 != 0 && (1..=20).contains(&part) {
                let new = Gathered {
                    index,
                    span: Span::default(),
                    head: [0; ENTRY],
                    stream: [0; ENTRY],
                    left: part,
                    sum,
                    letters: 0,
                };
                *set = Some(new);
            }
            let Some(now) = set.as_mut().filter(|set| set.left == part && set.sum == sum && part > 0) else {
                *set = None;
                return None;
            };
            now.span.push(place.0, place.1);
            now.left -= 1;
            for (n, letter) in long_letters(entry).into_iter().enumerate() {
                let at = usize::from(now.left) * PER_LONG + n;
                if letter == 0 || letter == 0xffff {
                    break;
                }
                if at < LONGEST_NAME {
                    self.name[at] = letter;
                    now.letters = now.letters.max(at + 1);
                }
            }
            return None;
        }
        let long = set.take().filter(|set| set.left == 0 && set.sum == u16::from(short_sum(entry)) && set.letters > 0);
        // The label of the card, and the two that lead back.
        if entry[11] & LABEL != 0 || entry[0] == b'.' {
            return None;
        }
        let (index, mut span, letters) = match long {
            Some(long) => (long.index, long.span, long.letters),
            None => (index, Span::default(), short_letters(entry, &mut self.name)),
        };
        span.push(place.0, place.1);
        Some(Found { index, span, head: *entry, stream: [0; ENTRY], letters: letters as u8, is_exfat: false })
    }

    fn gather_exfat(
        &mut self,
        set: &mut Option<Gathered>,
        index: u32,
        entry: &Raw,
        place: (u32, usize),
    ) -> Option<Found> {
        // A name of 255 letters makes 17 entries after the first two.
        if entry[0] == FILE && (2..=18).contains(&entry[1]) {
            let sum = set_sum(0, entry, true);
            let (span, stream) = (Span::default(), [0; ENTRY]);
            *set = Some(Gathered { index, span, head: *entry, stream, left: entry[1], sum, letters: 0 });
        }
        let now = set.as_mut()?;
        now.span.push(place.0, place.1);
        if now.span.len() > 1 {
            // A file is followed by its stream, and then by its name. Others may come after those.
            let number = usize::from(now.head[1] - now.left);
            let expected = if number == 0 { STREAM } else { LETTERS };
            let is_name = number >= 1 && (number - 1) * PER_LETTERS < usize::from(now.stream[3]);
            if now.left == 0 || (number == 0 || is_name) && entry[0] != expected || entry[0] & 0x40 == 0 {
                *set = None;
                return None;
            }
            now.left -= 1;
            now.sum = set_sum(now.sum, entry, false);
            if number == 0 {
                now.stream = *entry;
            } else if is_name {
                for n in 0..PER_LETTERS {
                    let at = (number - 1) * PER_LETTERS + n;
                    if at < usize::from(now.stream[3]) {
                        self.name[at] = word(entry, 2 + 2 * n) as u16;
                        now.letters = at + 1;
                    }
                }
            }
        }
        if now.left > 0 {
            return None;
        }
        let set = set.take()?;
        let letters = set.stream[3];
        let is_whole = u32::from(set.sum) == word(&set.head, 2) && letters > 0 && set.letters == usize::from(letters);
        is_whole.then_some(Found {
            index: set.index,
            span: set.span,
            head: set.head,
            stream: set.stream,
            letters,
            is_exfat: true,
        })
    }

    pub(crate) async fn find(&mut self, shape: &Shape, folder: Folder, name: &str) -> Result<Option<Found>, Error> {
        let mut walk = self.walk(shape, folder, 0).await?;
        self.find_with(shape, &mut walk, name, None).await
    }

    async fn find_with(
        &mut self,
        shape: &Shape,
        walk: &mut Walk,
        name: &str,
        mut room: Option<&mut Room>,
    ) -> Result<Option<Found>, Error> {
        while let Some(found) = self.next_with(shape, walk, room.as_deref_mut()).await? {
            if Name(&self.name[..found.letters.into()]).is(name) {
                return Ok(Some(found));
            }
            // A file of FAT also answers to its short name, for every system that reads the card.
            if !shape.is_exfat() {
                let mut short = [0; 12];
                let length = short_letters(&found.head, &mut short);
                if Name(&short[..length]).is(name) {
                    return Ok(Some(found));
                }
            }
        }
        Ok(None)
    }

    /// The folder at a path. When the one with the entries `barred` is on the way, it is an error.
    pub(crate) async fn folder(&mut self, shape: &Shape, path: &str, barred: Option<Span>) -> Result<Folder, Error> {
        let mut folder = Folder::root(shape);
        for name in path.split('/').filter(|name| !name.is_empty()) {
            let found = self.find(shape, folder, name).await?.ok_or(Error::NotFound)?;
            if !found.is_folder() {
                return Err(Error::NotAFolder);
            }
            folder = Folder::of(&found, shape)?;
            if barred.is_some() && folder.home == barred {
                return Err(Error::Inside);
            }
        }
        Ok(folder)
    }

    /// Free entries for a new name, for which the folder may grow, and the short name to give it. If the name is
    /// there already, and it is not at the entry `but`, it is an error.
    pub(crate) async fn make_room(
        &mut self,
        shape: &Shape,
        folder: &mut Folder,
        name: &str,
        but: Option<&Found>,
    ) -> Result<(Span, Short), Error> {
        let mut short = Short::new(name);
        let mut room = Room::new(NewSet::needs(shape, name, &short), short);
        let mut walk = self.walk(shape, *folder, 0).await?;
        while let Some(found) = self.find_with(shape, &mut walk, name, Some(&mut room)).await? {
            if but.is_none_or(|but| but.span != found.span) {
                return Err(Error::Exists);
            }
        }
        self.fill_room(shape, folder, &mut walk, &mut room).await?;
        if !short.whole && !shape.is_exfat() {
            let mut number = (!room.taken).trailing_zeros();
            while number >= u32::from(NUMBERED) && self.has_short(shape, *folder, &short.numbered(number)).await? {
                number += 1;
            }
            short.letters = short.numbered(number);
        }
        Ok((room.span, short))
    }

    /// Goes on past the last entry in use until there is room, and makes the folder larger for that.
    async fn fill_room(
        &mut self,
        shape: &Shape,
        folder: &mut Folder,
        walk: &mut Walk,
        room: &mut Room,
    ) -> Result<(), Error> {
        walk.index += u32::from(room.at_end);
        while !room.is_enough() {
            match self.step(shape, walk).await? {
                Some((block, at)) => room.free(block, at),
                None => self.grow(shape, folder, walk).await?,
            }
        }
        Ok(())
    }

    /// The entry with the label of the card, or a free one for it in its place.
    pub(crate) async fn label_place(&mut self, shape: &Shape, needs_one: bool) -> Result<Option<LabelPlace>, Error> {
        let mut folder = Folder::root(shape);
        let mut walk = self.walk(shape, folder, 0).await?;
        let mut room = Room::new(1, Short::new(""));
        while let Some((block, at)) = self.step(shape, &mut walk).await? {
            let slot = self.cache.load(&mut self.card, block).await?;
            let entry = raw(self.cache.get(slot), at);
            let (is_free, is_label) = if shape.is_exfat() {
                (entry[0] & IN_USE == 0, entry[0] == CARD_LABEL)
            } else {
                let is_free = matches!(entry[0], 0 | ERASED);
                (is_free, !is_free && entry[11] & 0x3f != LONG_NAME && entry[11] & LABEL != 0)
            };
            if is_label {
                return Ok(Some(LabelPlace { block, at, entry: Some(entry) }));
            }
            if is_free {
                room.free(block, at);
            }
            if entry[0] == 0 {
                break;
            }
        }
        if !needs_one {
            return Ok(None);
        }
        self.fill_room(shape, &mut folder, &mut walk, &mut room).await?;
        Ok(room.span.place(0).map(|(block, at)| LabelPlace { block, at, entry: None }))
    }

    async fn has_short(&mut self, shape: &Shape, folder: Folder, letters: &[u8; 11]) -> Result<bool, Error> {
        let mut walk = self.walk(shape, folder, 0).await?;
        while let Some(found) = self.next(shape, &mut walk).await? {
            if found.head[..11] == *letters {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// One more cluster of free entries. This is a change of its own: a folder with more room looks the same.
    async fn grow(&mut self, shape: &Shape, folder: &mut Folder, walk: &mut Walk) -> Result<(), Error> {
        let most = if shape.is_exfat() { MOST_EXFAT } else { MOST };
        if folder.is_fixed(shape) || walk.index >= most {
            return Err(Error::FolderFull);
        }
        // Whoever came here went through all that the folder has, which takes longer than one more cluster of zeros. So
        // only the first one is worth to come back for.
        let cluster = self.take_clean(shape, walk.cluster, folder.chain.count > 0).await?;
        let chain = self.attach(shape, folder.chain, walk.cluster).await?;
        if let Some(home) = folder.home.filter(|_| shape.is_exfat()) {
            let size = u64::from(chain.count) * shape.cluster();
            self.plan_place(&home, chain, size, size, true).await?;
        }
        self.decide(Chain::NONE)?;
        self.settle().await?;
        folder.chain = chain;
        walk.folder.chain = chain;
        if walk.cluster == 0 {
            walk.cluster = cluster;
        }
        Ok(())
    }

    /// Takes a cluster for a folder, and fills it with zeros. It is loose then, and `last` is as in [`Storage::take`]. In
    /// pieces a large one is the spare one until it is ready, so that others can use the card.
    pub(crate) async fn take_clean(&mut self, shape: &Shape, last: u32, in_one: bool) -> Result<u32, Error> {
        let size = 1 << shape.shift;
        let in_one = in_one || !self.is_in_pieces();
        if self.spare().is_none_or(|spare| !shape.can_lead(last, spare.cluster)) {
            let (cluster, _) = self.take(shape, last, 1).await?;
            if in_one || size <= PIECE || self.spare().is_some() {
                self.clean(shape, cluster, 0, size).await?;
                return Ok(cluster);
            }
            (self.loose, self.spare) = (Loose::NOTHING, Some(Spare { cluster, clean: 0 }));
        }
        loop {
            let Some(Spare { cluster, clean }) = self.spare() else { return Err(Error::Corrupt) };
            if clean == size {
                let chain = Chain { first: cluster, count: 1, solid: shape.is_exfat() };
                (self.loose, self.spare) = (Loose::of(chain, cluster), None);
                return Ok(cluster);
            }
            let count = PIECE.min(size - clean);
            self.clean(shape, cluster, clean, count).await?;
            self.spare = Some(Spare { cluster, clean: clean + count });
            if !in_one && clean + count < size {
                return Err(Error::Unfinished);
            }
        }
    }

    async fn clean(&mut self, shape: &Shape, cluster: u32, from: u32, count: u32) -> Result<(), Error> {
        let first = shape.block_of(cluster) + from;
        self.cache.forget_blocks(first, count);
        Ok(self.card.zero(first, count).await?)
    }

    /// Hangs what is loose on the end of a chain, in the plan, and gives the chain that this makes.
    pub(crate) async fn attach(&mut self, shape: &Shape, chain: Chain, last: u32) -> Result<Chain, Error> {
        let new = self.loose.chain;
        if new.first == 0 {
            return Ok(chain);
        }
        if chain.first == 0 {
            return Ok(new);
        }
        let count = chain.count.saturating_add(new.count);
        if chain.solid && new.solid && new.first == last + 1 {
            return Ok(Chain { count, ..chain });
        }
        // While the card says that the clusters are in a row, nobody reads the table for them, so it can be written.
        if new.solid {
            self.write_links(shape, new.first, new.count, Link::End).await?;
        }
        if chain.solid {
            self.link_solid(shape, chain, new.first).await?;
        } else {
            self.plan_link(shape, last, Link::To(new.first)).await?;
        }
        Ok(Chain { first: chain.first, count, solid: false })
    }

    /// Adds to the plan where a file is, how large it is, and that it changed just now.
    pub(crate) async fn plan_place(
        &mut self,
        span: &Span,
        chain: Chain,
        size: u64,
        valid: u64,
        changed: bool,
    ) -> Result<(), Error> {
        let now = self.now.packed();
        let (block, at) = span.place(0).ok_or(Error::Corrupt)?;
        let slot = self.cache.load(&mut self.card, block).await?;
        let mut head = raw(self.cache.get(slot), at);
        if !self.is_exfat() {
            let (block, at) = span.last().ok_or(Error::Corrupt)?;
            let slot = self.cache.load(&mut self.card, block).await?;
            head = raw(self.cache.get(slot), at);
            set_fat_place(&mut head, chain, size);
            if changed {
                head[22..26].copy_from_slice(&now.to_le_bytes());
            }
            return self.plan.write(block, at + 20, &head[20..]);
        }
        if changed {
            head[12..16].copy_from_slice(&now.to_le_bytes());
            // The hundredths, and the time zone, which nobody here knows.
            (head[21], head[23]) = (0, 0);
        }
        let mut sum = set_sum(0, &head, true);
        let mut stream = [0; ENTRY];
        for number in 1..span.len() {
            let (block, at) = span.place(number).ok_or(Error::Corrupt)?;
            let slot = self.cache.load(&mut self.card, block).await?;
            let mut entry = raw(self.cache.get(slot), at);
            if number == 1 {
                set_exfat_place(&mut entry, chain, size, valid);
                stream = entry;
            }
            sum = set_sum(sum, &entry, false);
        }
        head[2..4].copy_from_slice(&sum.to_le_bytes());
        self.plan.write(block, at + 2, &head[2..24])?;
        let (second, at) = span.place(1).ok_or(Error::Corrupt)?;
        if second != block {
            // The sum in the first block is about both, and a file with a wrong one is not there.
            self.plan.turns_here();
        }
        self.plan.write(second, at + 1, &stream[1..])
    }

    /// Adds a new file to the plan, in entries that are free.
    pub(crate) async fn plan_set(&mut self, span: &Span, set: &NewSet<'_>) -> Result<(), Error> {
        // A few entries in one block are one write. More of them are first written as not in use, which nobody
        // sees, and what the plan does is to wake them up.
        const FEW: usize = 7;
        let mut pieces = span.pieces();
        if let (Some(only), None) = (pieces.next(), pieces.next())
            && set.count <= FEW
        {
            let room = self.plan.room(only.block, only.at.into(), set.count * ENTRY)?;
            for (number, entry) in room.as_chunks_mut().0.iter_mut().enumerate() {
                *entry = set.entry(number);
            }
            return Ok(());
        }
        let mut number = 0;
        for piece in span.pieces() {
            let slot = self.cache.load(&mut self.card, piece.block).await?;
            let (entries, _) = self.cache.change(slot)[piece.at.into()..].as_chunks_mut();
            for entry in entries.iter_mut().take(piece.count.into()) {
                *entry = set.entry(number);
                entry[0] = asleep(entry[0], set.is_exfat);
                number += 1;
            }
            self.cache.store(&mut self.card, slot, piece.block).await?;
        }
        // The one that makes the others count goes last: on FAT it is at the end, and on exFAT at the start.
        let last = span.pieces().count() - 1;
        for turn in 0..=last {
            let turn = if set.is_exfat { last - turn } else { turn };
            let first: usize = span.pieces().take(turn).map(|piece| usize::from(piece.count)).sum();
            let Some(piece) = span.pieces().nth(turn) else { break };
            let room = self.plan.room_apart(piece.block, piece.at.into(), piece.count.into())?;
            for (n, byte) in room.iter_mut().enumerate() {
                *byte = set.entry(first + n)[0];
            }
        }
        Ok(())
    }

    /// Adds to the plan that some entries are no longer in use.
    pub(crate) async fn plan_erase(&mut self, span: &Span) -> Result<(), Error> {
        // The one that makes the others count goes first, for the same reason.
        let is_exfat = self.is_exfat();
        let last = span.pieces().count();
        for turn in 0..last {
            let Some(piece) = span.pieces().nth(if is_exfat { turn } else { last - 1 - turn }) else { break };
            let slot = self.cache.load(&mut self.card, piece.block).await?;
            let (entries, _) = self.cache.get(slot)[piece.at.into()..].as_chunks::<ENTRY>();
            let room = self.plan.room_apart(piece.block, piece.at.into(), piece.count.into())?;
            for (byte, entry) in room.iter_mut().zip(entries) {
                *byte = asleep(entry[0], is_exfat);
            }
        }
        Ok(())
    }

    /// The sum of a name, with the large letters of the card itself. Only the letters past the English ones can
    /// differ from one card to another.
    pub(crate) async fn name_sum(&mut self, shape: &Shape, name: &str) -> Result<u16, Error> {
        let mut length = 0;
        for (place, letter) in self.name.iter_mut().zip(name.encode_utf16()) {
            *place = upper(letter);
            length += 1;
        }
        if name.is_ascii() {
            return Ok(self.sum_of(length));
        }
        for (place, letter) in self.name.iter_mut().zip(name.encode_utf16()) {
            *place = letter;
        }
        let (mut cluster, mut letter, mut skips) = (shape.letters.first, 0u32, false);
        for number in 0..shape.letters_length / 2 {
            let in_cluster = number % (1 << (shape.shift + 8));
            if number > 0 && in_cluster == 0 {
                let index = (number >> (shape.shift + 8)) - 1;
                cluster = self.after(shape, shape.letters, cluster, index).await?.ok_or(Error::Corrupt)?;
            }
            let slot = self.cache.load(&mut self.card, shape.block_of(cluster) + in_cluster / 256).await?;
            let large = word(self.cache.get(slot), (in_cluster % 256) as usize * 2) as u16;
            if core::mem::take(&mut skips) {
                letter += u32::from(large);
            } else if large == 0xffff && letter < 0xffff {
                skips = true;
            } else {
                for (place, original) in self.name.iter_mut().zip(name.encode_utf16()) {
                    if u32::from(original) == letter {
                        *place = large;
                    }
                }
                letter += 1;
            }
        }
        Ok(self.sum_of(length))
    }

    fn sum_of(&self, length: usize) -> u16 {
        self.name[..length]
            .iter()
            .flat_map(|letter| letter.to_le_bytes())
            .fold(0, |sum: u16, byte| sum.rotate_right(1).wrapping_add(byte.into()))
    }

    fn is_exfat(&self) -> bool {
        self.shape.is_some_and(|shape| shape.is_exfat())
    }
}

pub(crate) struct LabelPlace {
    pub block: u32,
    pub at: usize,
    pub entry: Option<Raw>,
}

pub(crate) fn set_fat_place(head: &mut Raw, chain: Chain, size: u64) {
    head[20..22].copy_from_slice(&((chain.first >> 16) as u16).to_le_bytes());
    head[26..28].copy_from_slice(&(chain.first as u16).to_le_bytes());
    head[28..32].copy_from_slice(&(size as u32).to_le_bytes());
}

pub(crate) fn set_exfat_place(stream: &mut Raw, chain: Chain, size: u64, valid: u64) {
    // It can have clusters, and they are in a row or not.
    stream[1] = 0x01 | if chain.solid { 0x02 } else { 0 };
    stream[8..16].copy_from_slice(&valid.to_le_bytes());
    stream[20..24].copy_from_slice(&chain.first.to_le_bytes());
    stream[24..32].copy_from_slice(&size.to_le_bytes());
}
