// SPDX-License-Identifier: GPL-3.0-only

//! Which clusters are in use, and which one comes after which: the table of FAT, and the bitmap of exFAT with it.

use crate::{
    Error, Storage,
    blocks::{BLOCK, Block, Blocks},
    numbers::{long, word},
    shape::{Chain, Shape, System},
};

/// The numbers from here on end a chain of FAT12.
const END_12: u32 = 0xff8;

/// What the table says about a cluster.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Link {
    Free,
    To(u32),
    End,
}

impl Shape {
    /// Where the bytes of a cluster start in the table.
    pub(crate) fn cell(&self, cluster: u32) -> u32 {
        match self.system {
            System::Fat12 => cluster + cluster / 2,
            System::Fat16 => cluster * 2,
            System::Fat32 | System::ExFat => cluster * 4,
        }
    }

    /// A cell of FAT12 can lie across two blocks, and one of them is written first.
    fn is_split(&self, cluster: u32) -> bool {
        self.system == System::Fat12 && self.cell(cluster) as usize % BLOCK == BLOCK - 1
    }

    /// Whether the last cluster of a chain can get this one after it, or lose it again, without leading anywhere else
    /// on the way. [`Storage::plan_link`] writes a split cell so that its top is that of an end until both halves are
    /// there. So with the right low digits in the next cluster, half a link is an end for every system.
    pub(crate) fn can_lead(&self, last: u32, next: u32) -> bool {
        let low = if last.is_multiple_of(2) { 0x0ff } else { 0x00f };
        !self.is_split(last) || next | !low & 0xfff >= END_12
    }

    /// The bytes of a cluster in the table: which of their bits are its own, and what they get.
    fn cell_bytes(&self, cluster: u32, link: Link) -> impl DoubleEndedIterator<Item = (u32, u8, u8)> + use<> {
        let to = match link {
            Link::Free => 0,
            Link::To(next) => next,
            Link::End => u32::MAX,
        };
        // Three bytes of FAT12 have two clusters, and the top of a cell of FAT32 is not ours to change.
        let (mask, length) = match self.system {
            System::Fat12 if cluster.is_multiple_of(2) => (0x0fff, 2),
            System::Fat12 => (0xfff0, 2),
            System::Fat16 => (0xffff, 2),
            System::Fat32 => (0x0fff_ffff, 4),
            System::ExFat => (u32::MAX, 4),
        };
        let to = if mask == 0xfff0 { to << 4 } else { to } & mask;
        let at = self.cell(cluster);
        (0..length).map(move |n| (at + n, (mask >> (8 * n)) as u8, (to >> (8 * n)) as u8))
    }
}

/// What is left to free, and how far that got. Doing a step again does no harm, so a call can be dropped in it.
#[derive(Clone, Copy)]
pub(crate) struct Freeing {
    pub chain: Chain,
    /// Clusters in a row that are being freed now, and the chain that comes after them.
    pub step: Option<(u32, u32, Chain)>,
}

impl Freeing {
    pub const NOTHING: Self = Self::of(Chain::NONE);

    pub const fn of(chain: Chain) -> Self {
        Self { chain, step: None }
    }

    pub fn is_empty(&self) -> bool {
        self.chain.count == 0 && self.step.is_none()
    }
}

/// Which clusters of a chain in a row have their links in the table already, although nobody reads them there yet: the
/// first, and how many.
#[derive(Clone, Copy)]
pub(crate) struct Linked {
    first: u32,
    count: u32,
}

impl Linked {
    pub const NOTHING: Self = Self { first: 0, count: 0 };
}

/// A count of what is free that is not at its end.
#[derive(Clone, Copy)]
pub(crate) struct Counting {
    next: u32,
    free: u32,
}

impl Counting {
    pub const NOTHING: Self = Self { next: 2, free: 0 };
}

/// Clusters that are taken and that nothing on the card leads to yet.
#[derive(Clone, Copy)]
pub(crate) struct Loose {
    pub chain: Chain,
    pub last: u32,
    /// Clusters in a row that are being taken now.
    taking: Option<(u32, u32)>,
}

impl Loose {
    pub const NOTHING: Self = Self { chain: Chain::NONE, last: 0, taking: None };

    pub fn of(chain: Chain, last: u32) -> Self {
        Self { chain, last, taking: None }
    }

    pub fn is_empty(&self) -> bool {
        self.chain.first == 0 && self.taking.is_none()
    }

    /// Gives them all back.
    pub fn given_up(self) -> Freeing {
        Freeing { chain: self.chain, step: self.taking.map(|(first, count)| (first, count, self.chain)) }
    }
}

/// How many clusters are freed at once at most, so that finding out how many are in a row also ends.
const STRIDE: u32 = 4096;
/// The same in pieces, and for clusters that need no look at the table.
const SHORT_STRIDE: u32 = 128;
const SOLID_STRIDE: u32 = 8 * BLOCK as u32;
/// How many clusters are looked at from the best place on, before it can be any other.
const NEAR: u32 = 1024;
/// How much of a long work a call in pieces does: so many blocks are read, or become zeros, or a third of that is written
/// one by one. It is what 8 KB take.
pub(crate) const PIECE: u32 = 16;

impl<B: Blocks> Storage<B> {
    pub(crate) async fn link(&mut self, shape: &Shape, cluster: u32) -> Result<Link, Error> {
        if !shape.has(cluster) {
            return Err(Error::Corrupt);
        }
        let at = shape.cell(cluster) as usize;
        let block = shape.table + (at / BLOCK) as u32;
        let slot = self.cache.load(&mut self.card, block).await?;
        let here = self.cache.get(slot);
        let in_block = at % BLOCK;
        let (to, end) = match shape.system {
            System::Fat12 => {
                let low = u32::from(here[in_block]);
                let high = if in_block + 1 < BLOCK {
                    here[in_block + 1]
                } else {
                    let slot = self.cache.load(&mut self.card, block + 1).await?;
                    self.cache.get(slot)[0]
                };
                let both = low | u32::from(high) << 8;
                (if cluster.is_multiple_of(2) { both & 0xfff } else { both >> 4 }, END_12)
            }
            System::Fat16 => (word(here, in_block), 0xfff8),
            System::Fat32 => (long(here, in_block) & 0x0fff_ffff, 0x0fff_fff8),
            System::ExFat => (long(here, in_block), 0xffff_fff8),
        };
        Ok(match to {
            0 => Link::Free,
            to if to >= end => Link::End,
            to => Link::To(to),
        })
    }

    /// The cluster after this one, which is number `index` of its chain. `None` at the end.
    pub(crate) async fn after(
        &mut self,
        shape: &Shape,
        chain: Chain,
        cluster: u32,
        index: u32,
    ) -> Result<Option<u32>, Error> {
        if index + 1 >= chain.count {
            return Ok(None);
        }
        if chain.solid {
            return Ok(Some(cluster + 1));
        }
        match self.link(shape, cluster).await? {
            Link::To(next) if shape.has(next) => Ok(Some(next)),
            Link::End => Ok(None),
            Link::To(_) | Link::Free => Err(Error::Corrupt),
        }
    }

    /// Writes clusters in a row in the table: free, or each to the next one and the last to `last`.
    pub(crate) async fn write_links(&mut self, shape: &Shape, first: u32, count: u32, last: Link) -> Result<(), Error> {
        let end = first + count;
        let bytes = shape.cell(first)..shape.cell(end - 1) + 2;
        for block in bytes.start / BLOCK as u32..=(bytes.end - 1) / BLOCK as u32 {
            let start = block * BLOCK as u32;
            // The first cluster that can have a byte in this block. One too early does no harm.
            let from = match shape.system {
                System::Fat12 => (start * 2 / 3).saturating_sub(1),
                System::Fat16 => start / 2,
                System::Fat32 | System::ExFat => start / 4,
            }
            .max(first);
            let slot = self.cache.load(&mut self.card, shape.table + block).await?;
            let here = self.cache.change(slot);
            for cluster in (from..end).take_while(|&cluster| shape.cell(cluster) < start + BLOCK as u32) {
                let link = match last {
                    Link::Free => Link::Free,
                    last if cluster + 1 == end => last,
                    _ => Link::To(cluster + 1),
                };
                set_cell(here, start, shape, cluster, link);
            }
            // The first table is the one that is read, so it is written last. The other becomes the same, which
            // also mends what a power cut left different.
            for table in (0..shape.tables).rev() {
                let at = shape.table + table * shape.table_length + block;
                self.cache.store(&mut self.card, slot, at).await?;
            }
        }
        Ok(())
    }

    /// Adds to the plan that the end of a chain leads to a cluster, or that a chain now ends here, in every table. It is
    /// one of those that [`Shape::can_lead`] allows.
    pub(crate) async fn plan_link(&mut self, shape: &Shape, cluster: u32, link: Link) -> Result<(), Error> {
        for table in (0..shape.tables).rev() {
            let mut bytes = shape.cell_bytes(cluster, link);
            // An end comes with its top first, and goes with its top last.
            while let Some((at, mask, to)) = if link == Link::End { bytes.next_back() } else { bytes.next() } {
                let block = shape.table + table * shape.table_length + at / BLOCK as u32;
                let in_block = at as usize % BLOCK;
                let slot = self.cache.load(&mut self.card, block).await?;
                let byte = self.cache.get(slot)[in_block] & !mask | to;
                self.plan.write(block, in_block, &[byte])?;
            }
        }
        Ok(())
    }

    async fn write_bitmap(&mut self, shape: &Shape, first: u32, count: u32, used: bool) -> Result<(), Error> {
        let bits = BLOCK as u32 * 8;
        let (mut from, end) = (first - 2, first - 2 + count);
        while from < end {
            let until = ((from / bits + 1) * bits).min(end);
            let at = shape.bitmap + from / bits;
            let slot = self.cache.load(&mut self.card, at).await?;
            let here = self.cache.change(slot);
            for bit in from % bits..=(until - 1) % bits {
                let mask = 1 << (bit % 8);
                let byte = &mut here[(bit / 8) as usize];
                *byte = if used { *byte | mask } else { *byte & !mask };
            }
            self.cache.store(&mut self.card, slot, at).await?;
            from = until;
        }
        Ok(())
    }

    async fn is_free(&mut self, shape: &Shape, cluster: u32) -> Result<bool, Error> {
        if !shape.is_exfat() {
            return Ok(self.link(shape, cluster).await? == Link::Free);
        }
        let bit = (cluster - 2) as usize;
        let slot = self.cache.load(&mut self.card, shape.bitmap + (bit / 8 / BLOCK) as u32).await?;
        Ok(self.cache.get(slot)[bit / 8 % BLOCK] & 1 << (bit % 8) == 0)
    }

    /// Whether a call in pieces went through enough of a long work, which it began when the card had done `from`.
    pub(crate) fn is_enough(&self, from: u32) -> bool {
        self.is_in_pieces() && self.cache.work.wrapping_sub(from) >= PIECE
    }

    /// Free clusters in a row, up to as many as are wanted, that `last` can lead to: soon after `near`, or anywhere.
    async fn find_free(&mut self, shape: &Shape, near: u32, last: u32, wanted: u32) -> Result<(u32, u32), Error> {
        if self.is_full {
            return Err(Error::Full);
        }
        let end = shape.clusters + 2;
        if shape.is_split(last) {
            // Of the free ones only a few will do. The others are still for whoever comes next, so where this search
            // was is not kept. The table of FAT12 has a few blocks, and needs no pieces.
            let near = if shape.has(near) { near } else { 2 };
            for cluster in (near..end).chain(2..near) {
                if shape.can_lead(last, cluster) && self.is_free(shape, cluster).await? {
                    return Ok((cluster, self.count_row(shape, cluster, wanted).await?));
                }
            }
            return Err(Error::Full);
        }
        if shape.has(near) && near != self.near {
            for cluster in near..end.min(near.saturating_add(NEAR)) {
                if self.is_free(shape, cluster).await? {
                    let count = self.count_row(shape, cluster, wanted).await?;
                    if self.seen == 0 {
                        self.near = cluster + count;
                    }
                    return Ok((cluster, count));
                }
            }
        }
        if !shape.has(self.near) {
            self.near = 2;
        }
        let from = self.cache.work;
        while self.seen < shape.clusters {
            let cluster = self.near;
            if self.is_free(shape, cluster).await? {
                let count = self.count_row(shape, cluster, wanted).await?;
                (self.near, self.seen) = (cluster + count, self.seen + count);
                return Ok((cluster, count));
            }
            self.near = if cluster + 1 == end { 2 } else { cluster + 1 };
            self.seen += 1;
            if self.is_enough(from) {
                return Err(Error::Unfinished);
            }
        }
        (self.is_full, self.seen) = (true, 0);
        Err(Error::Full)
    }

    /// How many are free from a free cluster on, up to as many as are wanted.
    async fn count_row(&mut self, shape: &Shape, first: u32, wanted: u32) -> Result<u32, Error> {
        let mut count = 1;
        while count < wanted && shape.has(first + count) && self.is_free(shape, first + count).await? {
            count += 1;
        }
        Ok(count)
    }

    /// Keeps the count of what is free right, also one that is not at its end.
    fn count_change(&mut self, first: u32, count: u32, is_free: bool) {
        let change = |free: u32, count: u32| if is_free { free + count } else { free.saturating_sub(count) };
        self.free = self.free.map(|free| change(free, count));
        let Counting { next, free } = self.counting;
        self.counting.free = change(free, next.saturating_sub(first).min(count));
        if is_free {
            (self.is_full, self.seen) = (false, 0);
            let Linked { first: start, count: linked } = self.linked;
            if first < start + linked && start < first + count {
                self.linked = Linked::NOTHING;
            }
        }
    }

    /// Takes free clusters in a row, at most as many as are wanted, and hangs them on what is loose. The first ones are
    /// for after `last`, or for something new when that is 0. What is loose is given back by itself if nothing comes of
    /// it.
    pub(crate) async fn take(&mut self, shape: &Shape, last: u32, wanted: u32) -> Result<(u32, u32), Error> {
        self.hide_count(shape).await?;
        self.mend(shape).await?;
        let (near, leads) = match (self.loose.last, last) {
            (0, 0) => (self.near, 0),
            (0, last) => (last + 1, last),
            // Nobody sees what is loose, so its own links can go through anything.
            (loose, _) => (loose + 1, 0),
        };
        let (first, count) = self.find_free(shape, near, leads, wanted).await?;
        self.loose.taking = Some((first, count));
        self.count_change(first, count, false);
        let Loose { chain, last, .. } = self.loose;
        let follows = last != 0 && first == last + 1;
        let mut whole = Chain { first, count, solid: shape.is_exfat() };
        if shape.is_exfat() {
            self.write_bitmap(shape, first, count, true).await?;
            if last != 0 {
                whole = Chain { first: chain.first, count: chain.count + count, solid: chain.solid && follows };
                if !whole.solid {
                    self.write_links(shape, first, count, Link::End).await?;
                    if chain.solid {
                        self.write_links(shape, chain.first, chain.count, Link::To(first)).await?;
                    } else {
                        self.write_links(shape, last, 1, Link::To(first)).await?;
                    }
                }
            }
        } else if follows {
            // The end of what was there and all of this, in one go.
            self.write_links(shape, last, count + 1, Link::End).await?;
            whole = Chain { first: chain.first, count: chain.count + count, solid: false };
        } else {
            self.write_links(shape, first, count, Link::End).await?;
            if last != 0 {
                self.write_links(shape, last, 1, Link::To(first)).await?;
                whole = Chain { first: chain.first, count: chain.count + count, solid: false };
            }
        }
        self.loose = Loose { chain: whole, last: first + count - 1, taking: None };
        Ok((first, count))
    }

    /// Gives back only what a dropped call was taking, so that what was loose before it is whole again.
    pub(crate) async fn mend(&mut self, shape: &Shape) -> Result<(), Error> {
        let Loose { chain, last, taking: Some((first, count)) } = self.loose else { return Ok(()) };
        if shape.is_exfat() {
            self.write_bitmap(shape, first, count, false).await?;
        } else {
            self.write_links(shape, first, count, Link::Free).await?;
        }
        if last != 0 && !chain.solid {
            self.write_links(shape, last, 1, Link::End).await?;
        }
        self.count_change(first, count, true);
        self.loose.taking = None;
        Ok(())
    }

    /// Frees all that `self.freeing` has. In pieces, whatever the call did before counts too, and the rest is left.
    pub(crate) async fn free_all(&mut self, shape: &Shape) -> Result<(), Error> {
        loop {
            if self.is_enough(self.began) {
                return Ok(());
            }
            if let Some((first, count, rest)) = self.freeing.step {
                self.hide_count(shape).await?;
                if shape.is_exfat() {
                    self.write_bitmap(shape, first, count, false).await?;
                } else {
                    self.write_links(shape, first, count, Link::Free).await?;
                }
                self.freeing = Freeing::of(rest);
                self.count_change(first, count, true);
            }
            let chain = self.freeing.chain;
            if chain.count == 0 || !shape.has(chain.first) {
                self.freeing = Freeing::NOTHING;
                return Ok(());
            }
            self.freeing.step = if chain.solid {
                let count = if self.is_in_pieces() { chain.count.min(SOLID_STRIDE) } else { chain.count };
                let rest = Chain { first: chain.first + count, count: chain.count - count, solid: true };
                Some((chain.first, count, rest))
            } else {
                self.next_to_free(shape, chain).await?
            };
            if self.freeing.step.is_none() {
                self.freeing = Freeing::NOTHING;
                return Ok(());
            }
        }
    }

    async fn next_to_free(&mut self, shape: &Shape, chain: Chain) -> Result<Option<(u32, u32, Chain)>, Error> {
        let stride = if self.is_in_pieces() { SHORT_STRIDE } else { STRIDE };
        let mut count = 0;
        loop {
            let cluster = chain.first + count;
            let link = self.link(shape, cluster).await?;
            // A chain that ends in the air is as long as it goes. Freeing past that would hurt someone else.
            if link == Link::Free && !shape.is_exfat() {
                return Ok((count > 0).then_some((chain.first, count, Chain::NONE)));
            }
            count += 1;
            let left = if chain.count == Chain::ALL { Chain::ALL } else { chain.count - count };
            match link {
                Link::To(next) if left > 0 && shape.has(next) => {
                    if next != cluster + 1 || count == stride {
                        return Ok(Some((chain.first, count, Chain { first: next, count: left, solid: false })));
                    }
                }
                _ => return Ok(Some((chain.first, count, Chain::NONE))),
            }
        }
    }

    /// Writes the links of clusters in a row that go on to another one. The card still says that they are in a row, so
    /// nobody reads the table for them yet.
    pub(crate) async fn link_solid(&mut self, shape: &Shape, chain: Chain, next: u32) -> Result<(), Error> {
        if !B::IS_SHARED {
            return self.write_links(shape, chain.first, chain.count, Link::To(next)).await;
        }
        let from = self.cache.work;
        if self.linked.first != chain.first {
            self.linked = Linked { first: chain.first, count: 0 };
        }
        while self.linked.count + 1 < chain.count {
            if self.is_enough(from) {
                return Err(Error::Unfinished);
            }
            let first = chain.first + self.linked.count;
            let count = (chain.count - 1 - self.linked.count).min(SHORT_STRIDE);
            self.write_links(shape, first, count, Link::To(first + count)).await?;
            self.linked.count += count;
        }
        self.write_links(shape, chain.first + chain.count - 1, 1, Link::To(next)).await
    }

    /// How many clusters are free. FAT32 keeps the count, and for the others, or after someone else left it wrong,
    /// this reads the whole table once.
    pub(crate) async fn count_free(&mut self, shape: &Shape) -> Result<u32, Error> {
        let from = self.cache.work;
        loop {
            if let Some(free) = self.free {
                return Ok(free);
            }
            let Counting { next, free } = self.counting;
            if next == shape.clusters + 2 {
                self.free = Some(free);
                continue;
            }
            let is_free = self.is_free(shape, next).await?;
            self.counting = Counting { next: next + 1, free: free + u32::from(is_free) };
            if self.is_enough(from) {
                return Err(Error::Unfinished);
            }
        }
    }
}

fn set_cell(here: &mut Block, start: u32, shape: &Shape, cluster: u32, link: Link) {
    for (at, mask, to) in shape.cell_bytes(cluster, link) {
        if let Some(byte) = at.checked_sub(start).and_then(|at| here.get_mut(at as usize)) {
            *byte = *byte & !mask | to;
        }
    }
}
