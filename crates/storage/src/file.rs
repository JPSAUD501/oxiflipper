// SPDX-License-Identifier: GPL-3.0-only

use core::num::NonZeroU32;

use crate::{
    Error, Storage,
    blocks::{BLOCK, Blocks},
    entry::{ENTRY, Found, NewSet, Span, lasting, raw},
    names,
    plan::crc32,
    shape::{Chain, Shape},
    storage::{Held, NEW_FILE},
    table::{Link, PIECE},
};

const BLOCK_SIZE: u64 = BLOCK as u64;
/// How many bytes become zeros in one piece.
const ZEROS: u64 = PIECE as u64 * BLOCK_SIZE;
/// How many clusters a file gets at once while it is made longer: on exFAT it only takes them, and on FAT they are for the
/// next zeros.
const ROOM: u32 = 64;
const ROOM_EXFAT: u32 = 1024;

/// A file that was opened. It is only a note of where the file is, so there is nothing to close, and dropping it
/// loses nothing.
///
/// It stays with the name: after a [`Storage::save`] or a [`Storage::replace`] over the file, it has what is there
/// now. If the file is renamed or deleted, the next use gives [`Error::Changed`]. When it is a folder around it that
/// gets another name or place, it goes on as before. Only a file that takes its entries with the same name and the same
/// date of creation, to two seconds, cannot be told from it.
#[derive(Clone)]
pub struct File {
    span: Span,
    /// The sum of what tells it from another one that later has its entries.
    mark: u32,
    serial: u32,
    /// When it was last compared with the card.
    changes: u32,
    pub(crate) chain: Chain,
    pub(crate) size: u64,
    pub(crate) valid: u64,
    is_read_only: bool,
    /// Whoever has it holds the file.
    hold: Option<NonZeroU32>,
    at: Cursor,
    /// The clusters are where they were as long as nobody cut a file since.
    cuts: u32,
}

/// The cluster that was used last, and its number in the chain, so that going on from there does not start over.
#[derive(Clone, Copy, Default)]
pub(crate) struct Cursor {
    number: u32,
    cluster: u32,
}

impl File {
    fn of(found: &Found, mark: u32, shape: &Shape, (changes, cuts): (u32, u32)) -> Result<Self, Error> {
        Ok(Self {
            span: found.span,
            mark,
            serial: shape.serial,
            changes,
            chain: found.chain(shape)?,
            size: found.size(),
            valid: found.valid(),
            is_read_only: found.is_read_only(),
            hold: None,
            at: Cursor::default(),
            cuts,
        })
    }

    /// In bytes, as of the last call that used it.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// It says that it is only for reading.
    pub fn is_read_only(&self) -> bool {
        self.is_read_only
    }
}

/// What to write: bytes, or as many zeros.
#[derive(Clone, Copy)]
pub(crate) enum Bytes<'a> {
    These(&'a [u8]),
    Zeros(u64),
}

impl<'a> Bytes<'a> {
    fn len(&self) -> u64 {
        match self {
            Self::These(bytes) => bytes.len() as u64,
            Self::Zeros(count) => *count,
        }
    }

    fn split(self, at: u64) -> (Self, Self) {
        match self {
            Self::These(bytes) => {
                let (first, rest) = bytes.split_at(usize::try_from(at).unwrap_or(usize::MAX).min(bytes.len()));
                (Self::These(first), Self::These(rest))
            }
            Self::Zeros(count) => (Self::Zeros(at.min(count)), Self::Zeros(count.saturating_sub(at))),
        }
    }

    fn copy_to(&self, into: &mut [u8]) {
        match self {
            Self::These(bytes) => into.copy_from_slice(bytes),
            Self::Zeros(_) => into.fill(0),
        }
    }
}

impl<B: Blocks> Storage<B> {
    pub async fn open(&mut self, path: &str) -> Result<File, Error> {
        let shape = self.begin_to_read().await?;
        match self.open_inside(&shape, path).await {
            Ok(file) => Ok(file),
            Err(error) => self.failed(error),
        }
    }

    async fn open_inside(&mut self, shape: &Shape, path: &str) -> Result<File, Error> {
        let found = self.at(shape, path).await?;
        if found.is_folder() {
            return Err(Error::IsAFolder);
        }
        self.check_free(&found.span)?;
        let (found, mark) = self.found_at(shape, found.span).await?;
        File::of(&found, mark, shape, (self.changes, self.cuts))
    }

    /// Opens a file for one user alone. Until that one [lets it go](Self::let_go) or the card is gone, nobody else can open,
    /// read, change, rename or delete it: they get [`Error::InUse`], also with a [`File`] from before. It still is in the
    /// lists. One file can be held at a time.
    pub async fn hold(&mut self, path: &str) -> Result<File, Error> {
        if self.held.is_some() {
            return Err(Error::InUse);
        }
        let file = self.open(path).await?;
        self.holds = self.holds.wrapping_add(1).max(1);
        let hold = NonZeroU32::new(self.holds);
        self.held = hold.map(|hold| Held { hold, span: file.span });
        Ok(File { hold, ..file })
    }

    /// The file that is held is everybody's again. Whoever held it gets [`Error::Changed`] from here on.
    pub fn let_go(&mut self) {
        self.held = None;
    }

    pub(crate) fn check_free(&self, span: &Span) -> Result<(), Error> {
        if self.held.as_ref().is_some_and(|held| held.span == *span) { Err(Error::InUse) } else { Ok(()) }
    }

    /// What some entries have now, and the sum of what lasts in them.
    async fn found_at(&mut self, shape: &Shape, span: Span) -> Result<(Found, u32), Error> {
        let is_exfat = shape.is_exfat();
        let mut found = Found { index: 0, span, head: [0; ENTRY], stream: [0; ENTRY], letters: 0, is_exfat };
        let mut mark = 0u32;
        for number in 0..span.len() {
            let (block, at) = span.place(number).ok_or(Error::Corrupt)?;
            let slot = self.cache.load(&mut self.card, block).await?;
            let entry = raw(self.cache.get(slot), at);
            match number {
                1 if is_exfat => found.stream = entry,
                // On FAT it is the last one.
                _ if number == 0 || !is_exfat => found.head = entry,
                _ => {}
            }
            mark = mark.rotate_left(1) ^ crc32(&lasting(entry, is_exfat));
        }
        Ok((found, mark))
    }

    /// Makes a file with nothing in it. For one that is complete from the start, there is [`Storage::save`].
    pub async fn create(&mut self, path: &str) -> Result<File, Error> {
        let shape = self.begin().await?;
        let result = self.create_inside(&shape, path).await;
        self.end(result).await?;
        self.open(path).await
    }

    async fn create_inside(&mut self, shape: &Shape, path: &str) -> Result<(), Error> {
        let (folder, name) = names::split_path(path).ok_or(Error::IsAFolder)?;
        names::check(name)?;
        let mut folder = self.folder(shape, folder, None).await?;
        let (span, short) = self.make_room(shape, &mut folder, name, None).await?;
        let (head, stream) = self.new_entry(shape, NEW_FILE);
        let sum = self.name_sum(shape, name).await?;
        self.plan_set(&span, &NewSet::new(shape, name, head, stream, short, sum)).await?;
        self.decide(Chain::NONE)
    }

    /// Makes sure that a file is still what it was when it was opened.
    pub(crate) async fn refresh(&mut self, shape: &Shape, file: &mut File) -> Result<(), Error> {
        if file.serial != shape.serial {
            return Err(Error::Changed);
        }
        match &self.held {
            Some(held) if Some(held.hold) == file.hold => {}
            _ if file.hold.is_some() => return Err(Error::Changed),
            _ => self.check_free(&file.span)?,
        }
        if file.changes == self.changes {
            return Ok(());
        }
        let (found, mark) = self.found_at(shape, file.span).await?;
        if mark != file.mark || found.is_folder() {
            return Err(Error::Changed);
        }
        let now = File::of(&found, mark, shape, (self.changes, self.cuts))?;
        let is_whole = now.chain.first == file.chain.first && now.cuts == file.cuts;
        *file = File { at: if is_whole { file.at } else { now.at }, hold: file.hold, ..now };
        Ok(())
    }

    /// Reads from a place of a file. Gives how much there was, which is less than the room only at its end.
    pub async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let shape = self.begin_to_read().await?;
        match self.read_inside(&shape, file, at, into).await {
            Ok(count) => Ok(count),
            Err(error) => self.failed(error),
        }
    }

    pub(crate) async fn read_inside(
        &mut self,
        shape: &Shape,
        file: &mut File,
        at: u64,
        into: &mut [u8],
    ) -> Result<usize, Error> {
        self.refresh(shape, file).await?;
        let length = into.len().min(usize::try_from(file.size.saturating_sub(at)).unwrap_or(usize::MAX));
        // What was never written has whatever was on the card before, which is not of this file.
        let known = length.min(usize::try_from(file.valid.saturating_sub(at)).unwrap_or(usize::MAX));
        let (mut into, rest) = into[..length].split_at_mut(known);
        rest.fill(0);
        let mut at = at;
        while !into.is_empty() {
            let (block, left) = self.run(shape, file.chain, &mut file.at, at, into.len() as u64).await?;
            let in_block = (at % BLOCK_SIZE) as usize;
            let count = if in_block == 0 && into.len() >= BLOCK {
                let count = into.len().min(usize::try_from(left).unwrap_or(usize::MAX));
                let (blocks, _) = into[..count].as_chunks_mut::<BLOCK>();
                self.card.read(block, blocks).await?;
                blocks.len() * BLOCK
            } else {
                let count = into.len().min(BLOCK - in_block);
                let slot = self.cache.load(&mut self.card, block).await?;
                into[..count].copy_from_slice(&self.cache.get(slot)[in_block..in_block + count]);
                count
            };
            at += count as u64;
            into = &mut into[count..];
        }
        Ok(length)
    }

    /// The block of a place in a chain, and how many bytes come in a row from there, as far as it is worth to know.
    pub(crate) async fn run(
        &mut self,
        shape: &Shape,
        chain: Chain,
        cursor: &mut Cursor,
        at: u64,
        wanted: u64,
    ) -> Result<(u32, u64), Error> {
        let number = u32::try_from(at / shape.cluster()).map_err(|_| Error::Corrupt)?;
        let in_cluster = at % shape.cluster();
        if number >= chain.count {
            return Err(Error::Corrupt);
        }
        if chain.solid {
            *cursor = Cursor { number, cluster: chain.first + number };
        } else if cursor.cluster == 0 || cursor.number > number {
            *cursor = Cursor { number: 0, cluster: chain.first };
        }
        let from = self.cache.work;
        while cursor.number < number {
            if self.is_enough(from) {
                return Err(Error::Unfinished);
            }
            let next = self.after(shape, chain, cursor.cluster, cursor.number).await?.ok_or(Error::Corrupt)?;
            *cursor = Cursor { number: cursor.number + 1, cluster: next };
        }
        if !shape.has(cursor.cluster) {
            return Err(Error::Corrupt);
        }
        let block = shape.block_of(cursor.cluster) + (in_cluster / BLOCK_SIZE) as u32;
        let mut left = shape.cluster() - in_cluster;
        while left < wanted {
            match self.after(shape, chain, cursor.cluster, cursor.number).await? {
                Some(next) if next == cursor.cluster + 1 && shape.has(next) => {
                    *cursor = Cursor { number: cursor.number + 1, cluster: next };
                    left += shape.cluster();
                }
                _ => break,
            }
        }
        Ok((block, left))
    }

    /// Writes bytes in clusters in a row. What is after them in their last block is lost, so nothing may be there.
    pub(crate) async fn fill(&mut self, block: u32, in_block: usize, bytes: Bytes<'_>) -> Result<(), Error> {
        let (mut block, mut bytes) = (block, bytes);
        if in_block > 0 {
            let (first, rest) = bytes.split((BLOCK - in_block) as u64);
            let slot = self.cache.load(&mut self.card, block).await?;
            first.copy_to(&mut self.cache.change(slot)[in_block..in_block + first.len() as usize]);
            self.cache.store(&mut self.card, slot, block).await?;
            block += 1;
            bytes = rest;
        }
        let count = (bytes.len() / BLOCK_SIZE) as u32;
        let (whole, rest) = bytes.split(u64::from(count) * BLOCK_SIZE);
        if count > 0 {
            self.cache.forget_blocks(block, count);
            match whole {
                Bytes::These(whole) => self.card.write(block, whole.as_chunks::<BLOCK>().0).await?,
                Bytes::Zeros(_) => self.card.zero(block, count).await?,
            }
        }
        if rest.len() > 0 {
            let slot = self.cache.blank();
            rest.copy_to(&mut self.cache.change(slot)[..rest.len() as usize]);
            self.cache.store(&mut self.card, slot, block + count).await?;
        }
        Ok(())
    }

    /// Writes to a place of a file, and gives how much of it that was.
    ///
    /// All that comes after what the file has goes in one call, whole or not at all, and a gap before it becomes
    /// zeros. Over what the file has already, a call ends with the block, because that is what the card can change
    /// as one. It then has to be called again for the rest, and it does not touch the date of the file.
    ///
    /// In pieces, a gap of more than 8 KB closes from its start, and what is closed stays so. When it is past the end, the
    /// file has grown by that much.
    pub async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        let shape = self.begin().await?;
        let result = self.write_inside(&shape, file, at, bytes).await;
        let count = self.end(result).await?;
        self.follow(file);
        Ok(count)
    }

    /// The file is as the last change left it, and that one was its own.
    pub(crate) fn follow(&self, file: &mut File) {
        (file.changes, file.cuts) = (self.changes, self.cuts);
    }

    async fn write_inside(&mut self, shape: &Shape, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.refresh(shape, file).await?;
        if file.is_read_only {
            return Err(Error::Protected);
        }
        if bytes.is_empty() {
            return Ok(0);
        }
        if at < file.valid {
            let in_block = (at % BLOCK_SIZE) as usize;
            let known = usize::try_from(file.valid - at).unwrap_or(usize::MAX);
            let count = bytes.len().min(BLOCK - in_block).min(known);
            let (block, _) = self.run(shape, file.chain, &mut file.at, at, 1).await?;
            let slot = self.cache.load(&mut self.card, block).await?;
            self.cache.change(slot)[in_block..in_block + count].copy_from_slice(&bytes[..count]);
            self.cache.store(&mut self.card, slot, block).await?;
            return Ok(count);
        }
        if self.is_in_pieces() && at - file.valid > ZEROS {
            check_size(shape, at)?;
            let zeros = ZEROS - file.valid % ZEROS;
            self.add(shape, file, file.valid, Bytes::Zeros(zeros), 0).await?;
            self.settle().await?;
            self.follow(file);
            return Err(Error::Unfinished);
        }
        self.add(shape, file, at, Bytes::These(bytes), 0).await?;
        Ok(bytes.len())
    }

    /// Puts bytes at a place where the file has none yet. New clusters are for the file up to the size of `room`.
    async fn add(&mut self, shape: &Shape, file: &mut File, at: u64, bytes: Bytes<'_>, room: u64) -> Result<(), Error> {
        let end = at.checked_add(bytes.len()).ok_or(Error::TooLarge)?;
        let size = end.max(file.size);
        check_size(shape, size)?;
        let takes = end.max(room);

        // First the room that the file has after its last byte, which nobody reads yet, and then new clusters. A file of
        // FAT can have more of that than its size says, as while it is made longer, or after a power cut.
        let mut has = shape.clusters_for(file.size).max(u32::from(file.chain.first != 0));
        let mut last = 0;
        if has > 0 && u64::from(has) * shape.cluster() < size {
            let start = u64::from(has - 1) * shape.cluster();
            // The first bytes go there, and in pieces it is not far from there to the end.
            self.run(shape, file.chain, &mut file.at, start.min(file.valid), 1).await?;
            let mut place = file.at;
            self.run(shape, file.chain, &mut place, start, 1).await?;
            last = place.cluster;
        }
        while !shape.is_exfat()
            && has > 0
            && u64::from(has) * shape.cluster() < size
            && let Link::To(next) = self.link(shape, last).await?
            && shape.has(next)
            && self.link(shape, next).await? != Link::Free
        {
            (last, has) = (next, has + 1);
        }
        let mut place = file.valid;
        let room = u64::from(has) * shape.cluster();
        for part in [Bytes::Zeros(at - file.valid), bytes] {
            let mut part = part;
            while part.len() > 0 {
                let (block, left) = if place < room {
                    self.run(shape, file.chain, &mut file.at, place, part.len()).await?
                } else {
                    self.new_room(shape, last, place - room, takes - place).await?
                };
                let left = if place < room { left.min(room - place) } else { left };
                let (now, rest) = part.split(left);
                self.fill(block, (place % BLOCK_SIZE) as usize, now).await?;
                place += now.len();
                part = rest;
            }
        }
        let chain = self.attach(shape, file.chain, last).await?;
        self.plan_place(&file.span, chain, size, end, true).await?;
        self.decide(Chain::NONE)?;
        (file.chain, file.size, file.valid) = (chain, size, end);
        Ok(())
    }

    /// As [`Storage::write`], for the image of a disk: whole blocks over what the file has already go to the card together,
    /// as many as lie in a row. That is a lot faster, and the power can cut it between two of them, as on any disk.
    pub async fn write_over(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        let shape = self.begin().await?;
        let result = self.write_over_inside(&shape, file, at, bytes).await;
        let count = self.end(result).await?;
        self.follow(file);
        Ok(count)
    }

    async fn write_over_inside(
        &mut self,
        shape: &Shape,
        file: &mut File,
        at: u64,
        bytes: &[u8],
    ) -> Result<usize, Error> {
        self.refresh(shape, file).await?;
        let known = usize::try_from(file.valid.saturating_sub(at)).unwrap_or(usize::MAX).min(bytes.len());
        let (blocks, _) = bytes[..known].as_chunks::<BLOCK>();
        if blocks.is_empty() || !at.is_multiple_of(BLOCK_SIZE) || file.is_read_only {
            return self.write_inside(shape, file, at, bytes).await;
        }
        let wanted = blocks.as_flattened().len();
        let (block, left) = self.run(shape, file.chain, &mut file.at, at, wanted as u64).await?;
        let count = wanted.min(usize::try_from(left).unwrap_or(usize::MAX)) / BLOCK;
        self.cache.forget_blocks(block, count as u32);
        self.card.write(block, &blocks[..count]).await?;
        Ok(count * BLOCK)
    }

    /// Makes a file longer, up to a size, and says how long it is now. A call only does a part, so it is called until that
    /// is the size. What the file gets reads as zeros.
    ///
    /// On exFAT only the room is taken, because there a file knows up to where it was written. The first write far behind
    /// that makes zeros of all that is before it. FAT knows no such thing, so the zeros are written here, 8 KB in a call:
    /// if not, the file would have what was deleted on the card before, and take it along wherever it goes.
    pub async fn lengthen(&mut self, file: &mut File, size: u64) -> Result<u64, Error> {
        let shape = self.begin().await?;
        let result = self.lengthen_inside(&shape, file, size).await;
        self.end(result).await?;
        self.follow(file);
        Ok(file.size)
    }

    async fn lengthen_inside(&mut self, shape: &Shape, file: &mut File, size: u64) -> Result<(), Error> {
        self.refresh(shape, file).await?;
        if file.is_read_only {
            return Err(Error::Protected);
        }
        if size <= file.size {
            return Ok(());
        }
        check_size(shape, size)?;
        let wanted = shape.clusters_for(size);
        if file.chain.first == 0 && self.free.is_some_and(|free| free < wanted) {
            return Err(Error::Full);
        }
        if !shape.is_exfat() {
            let zeros = (ZEROS - file.size % ZEROS).min(size - file.size);
            let room = size.min(file.size + u64::from(ROOM) * shape.cluster());
            return self.add(shape, file, file.size, Bytes::Zeros(zeros), room).await;
        }
        let (mut has, mut last) = (shape.clusters_for(file.size), 0);
        if has < wanted {
            if has > 0 {
                let start = u64::from(has - 1) * shape.cluster();
                self.run(shape, file.chain, &mut file.at, start, 1).await?;
                last = file.at.cluster;
            }
            has += self.take(shape, last, (wanted - has).min(ROOM_EXFAT)).await?.1;
        }
        let size = size.min(u64::from(has) * shape.cluster());
        let chain = self.attach(shape, file.chain, last).await?;
        self.plan_place(&file.span, chain, size, file.valid, true).await?;
        self.decide(Chain::NONE)?;
        (file.chain, file.size) = (chain, size);
        Ok(())
    }

    /// Room at a place of the loose clusters, which takes more of them when the place is after the last one. `last` is
    /// as in [`Storage::take`].
    pub(crate) async fn new_room(
        &mut self,
        shape: &Shape,
        last: u32,
        at: u64,
        wanted: u64,
    ) -> Result<(u32, u64), Error> {
        let number = (at / shape.cluster()) as u32;
        if number >= self.loose.chain.count {
            let more = shape.clusters_for(at + wanted) - self.loose.chain.count;
            let (first, count) = self.take(shape, last, more).await?;
            return Ok((shape.block_of(first), u64::from(count) * shape.cluster()));
        }
        // It is in the last cluster that was taken, or a dropped call left more than it used.
        let mut cursor = Cursor::default();
        if number + 1 == self.loose.chain.count {
            cursor = Cursor { number, cluster: self.loose.last };
        }
        self.run(shape, self.loose.chain, &mut cursor, at, wanted).await
    }

    /// Cuts the end of a file off. It never makes one longer, for that there is [`Storage::lengthen`].
    pub async fn shorten(&mut self, file: &mut File, size: u64) -> Result<(), Error> {
        let shape = self.begin().await?;
        let result = self.shorten_inside(&shape, file, size).await;
        self.end(result).await?;
        self.follow(file);
        Ok(())
    }

    async fn shorten_inside(&mut self, shape: &Shape, file: &mut File, size: u64) -> Result<(), Error> {
        self.refresh(shape, file).await?;
        if file.is_read_only {
            return Err(Error::Protected);
        }
        if size >= file.size {
            return Ok(());
        }
        let keeps = shape.clusters_for(size);
        let (mut chain, mut spare, mut cut) = (file.chain, Chain::NONE, None);
        if keeps == 0 {
            (chain, spare) = (Chain::NONE, file.chain);
        } else if chain.solid {
            spare = Chain { first: chain.first + keeps, count: chain.count - keeps, solid: true };
            chain.count = keeps;
        } else {
            let start = u64::from(keeps - 1) * shape.cluster();
            self.run(shape, chain, &mut file.at, start, 1).await?;
            let (mut last, mut number) = (file.at.cluster, keeps);
            while number <= shape.clusters
                && let Some(next) = self.after(shape, chain, last, number - 1).await?
            {
                if shape.can_lead(last, next) {
                    cut = Some(last);
                    let count = if chain.count == Chain::ALL { Chain::ALL } else { chain.count - number };
                    spare = Chain { first: next, count, solid: false };
                    break;
                }
                // The file keeps this one too, for when it grows again.
                (last, number) = (next, number + 1);
            }
            if chain.count != Chain::ALL {
                chain.count = number;
            }
        }
        let valid = file.valid.min(size);
        // The size comes first: a file with more clusters than it needs is one that every system can read.
        self.plan_place(&file.span, chain, size, valid, true).await?;
        if let Some(last) = cut {
            self.plan_link(shape, last, Link::End).await?;
        }
        self.decide(spare)?;
        (file.chain, file.size, file.valid) = (chain, size, valid);
        file.at = Cursor::default();
        Ok(())
    }
}

/// FAT keeps the size in 32 bits.
pub(crate) fn check_size(shape: &Shape, size: u64) -> Result<(), Error> {
    let most = if shape.is_exfat() { u64::from(shape.clusters) * shape.cluster() } else { u64::from(u32::MAX) };
    if size > most { Err(Error::TooLarge) } else { Ok(()) }
}
