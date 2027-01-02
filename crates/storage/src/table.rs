// SPDX-License-Identifier: GPL-3.0-only

//! Which clusters are in use, and which one comes after which: the table of FAT, and the bitmap of exFAT with it. All of it
//! goes one cluster at a time.

use crate::{
    Error, Volume,
    blocks::{BLOCK, Blocks},
    folder::Span,
};

const SIZE: u32 = BLOCK as u32;
/// How the table says that a chain ends. It says so with any of eight numbers, and they are all this one here.
pub(crate) const END: u32 = u32::MAX;
/// The count of a chain of FAT, which only the links know.
pub(crate) const ALL: u32 = u32::MAX;
/// How much of a long work a call in pieces does: so many blocks are read, or become zeros, or a third of that is written
/// one by one. It is what 8 KB take.
pub(crate) const PIECE: u32 = 16;

/// Something that has clusters: in a row, or linked by the table. A call works on a few of them, and each has its place in
/// the volume, so that nothing hands them around: a function gets the number of one.
#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct Node {
    /// 0 when there is nothing, and 1 for the root of FAT12 and FAT16, which has blocks and no clusters.
    pub first: u32,
    pub count: u32,
    /// The cluster that was used last, and its number.
    pub cluster: u32,
    pub number: u32,
    /// They are in a row, and the table says nothing about them. Only exFAT does this.
    pub solid: bool,
    /// The entries that lead here. The root has none.
    pub span: Span,
    pub size: u64,
    /// How much of the size was ever written. The rest reads as zeros.
    pub valid: u64,
}

impl Node {
    pub const NONE: Self =
        Self { first: 0, count: 0, cluster: 0, number: 0, solid: false, span: Span::NONE, size: 0, valid: 0 };
}

/// The file that the call is about.
pub(crate) const FILE: usize = 0;
/// Clusters that are taken and that nothing on the card leads to yet.
pub(crate) const LOOSE: usize = 1;
pub(crate) const FREEING: usize = 2;
/// What is free once the change is decided.
pub(crate) const BEFORE: usize = 3;
/// The folder where the last path led.
pub(crate) const FOLDER: usize = 4;
pub(crate) const ROOT: usize = 5;
pub(crate) const SAVING: usize = 6;
/// The large letters of an exFAT card.
pub(crate) const CASES: usize = 7;
pub(crate) const NODES: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cell {
    Read,
    Write,
    Plan,
}

impl<B: Blocks> Volume<B> {
    pub(crate) fn is_exfat(&self) -> bool {
        self.s.is_exfat
    }

    pub(crate) fn has(&self, cluster: u32) -> bool {
        cluster.wrapping_sub(2) < self.s.clusters
    }

    #[inline(never)]
    pub(crate) fn block_of(&self, cluster: u32) -> u32 {
        self.s.heap + ((cluster - 2) << self.s.shift)
    }

    /// Whether a call in pieces went through enough of a long work, which it began when the card had done `from`.
    pub(crate) fn is_enough(&self, from: u32) -> bool {
        B::IS_SHARED && self.in_pieces && self.work.wrapping_sub(from) >= PIECE
    }

    /// What the table says about a cluster, or is to say, on the card or in the plan. A cell of FAT12 starts in the middle
    /// of a byte for every other cluster, and can lie across two blocks.
    pub(crate) fn cell(&mut self, cluster: u32, how: Cell, to: u32) -> Option<u32> {
        let half = cluster * self.s.width;
        let odd = half % 2 * 4;
        let mask = self.s.mask << odd;
        let count = self.s.width.div_ceil(2);
        let mut value = 0;
        for number in 0..count {
            // In the plan, an end comes with its top first, and goes with its top last.
            let byte = if how == Cell::Plan && to == END { count - 1 - number } else { number };
            let at = half / 2 + byte;
            let (block, place) = (self.s.table + at / SIZE, (at % SIZE) as usize);
            let (mask, new) = ((mask >> (8 * byte)) as u8, (to << odd >> (8 * byte)) as u8);
            let here = match how {
                Cell::Read => {
                    value |= u32::from(self.load(block)?[place]) << (8 * byte);
                    continue;
                }
                Cell::Write => &mut self.change(block)?[place],
                Cell::Plan => &mut self.plan_word(block, place / 4)?[place % 4],
            };
            *here = *here & !mask | new & mask;
        }
        value = value >> odd & self.s.mask;
        Some(if value >= self.s.mask - 7 { END } else { value })
    }

    pub(crate) fn next_of(&mut self, cluster: u32) -> Option<u32> {
        self.cell(cluster, Cell::Read, 0)
    }

    /// A cell of FAT12 can lie across two blocks, and one of them is written first.
    fn is_split(&self, cluster: u32) -> bool {
        self.s.width == 3 && cluster * 3 / 2 % SIZE == SIZE - 1
    }

    /// Whether the last cluster of a chain can get this one after it, or lose it again, without leading anywhere else
    /// on the way. The plan writes a split cell so that its top is that of an end until both halves are there. So with the
    /// right low digits in the next cluster, half a link is an end for every system.
    pub(crate) fn can_lead(&self, last: u32, next: u32) -> bool {
        let low = if last.is_multiple_of(2) { 0xff } else { 0x0f };
        !self.is_split(last) || next | !low & 0xfff >= 0xff8
    }

    pub(crate) fn is_free(&mut self, cluster: u32) -> Option<bool> {
        if !self.is_exfat() {
            return Some(self.next_of(cluster)? == 0);
        }
        let bit = cluster - 2;
        let here = self.load(self.s.bitmap + bit / (8 * SIZE))?;
        Some(here[(bit / 8 % SIZE) as usize] >> (bit % 8) & 1 == 0)
    }

    /// Counts a cluster that is now in use or free, and says so in the bitmap. Its block is there already.
    fn note_use(&mut self, cluster: u32, is_used: bool) -> Option<()> {
        let bit = cluster - 2;
        if self.is_exfat() {
            let here = &mut self.change(self.s.bitmap + bit / (8 * SIZE))?[(bit / 8 % SIZE) as usize];
            *here = *here & !(1 << (bit % 8)) | u8::from(is_used) << (bit % 8);
        } else if !is_used {
            self.cell(cluster, Cell::Write, 0)?;
        }
        if bit < self.s.counted {
            self.s.free = if is_used { self.s.free.saturating_sub(1) } else { self.s.free + 1 };
        }
        Some(())
    }

    /// Goes to a cluster of a node. If it ends before, this stays at its last one and gives `false`.
    pub(crate) fn seek(&mut self, node: usize, number: u32) -> Option<bool> {
        let node = node % NODES;
        let it = &mut self.s.n[node];
        if it.first == 0 {
            return Some(false);
        }
        let to = number.min(it.count - 1);
        if it.solid {
            (it.number, it.cluster) = (to, it.first + to);
        } else if it.cluster == 0 || it.number > to {
            (it.number, it.cluster) = (0, it.first);
        }
        let from = self.work;
        while self.s.n[node].number < to {
            // Who goes through a folder does not come back to go on.
            if self.is_enough(from) && node != FOLDER {
                return self.no(Error::Unfinished);
            }
            let next = self.next_of(self.s.n[node].cluster)?;
            if next == END {
                break;
            }
            if !self.has(next) || self.s.n[node].number > self.s.clusters {
                return self.no(Error::Corrupt);
            }
            self.s.n[node].cluster = next;
            self.s.n[node].number += 1;
        }
        if self.has(self.s.n[node].cluster) { Some(self.s.n[node].number == number) } else { self.no(Error::Corrupt) }
    }

    /// The block with this number of a node, and 0 after its end. One that grows goes on in what is loose, and takes more.
    pub(crate) fn block(&mut self, node: usize, number: u32, grows: bool) -> Option<u32> {
        let node = node % NODES;
        if self.s.n[node].first == 1 {
            return Some(if number < self.s.n[node].count { self.s.fixed_root + number } else { 0 });
        }
        let mut of = node;
        let mut wanted = number >> self.s.shift;
        if !self.seek(node, wanted)? {
            if !grows {
                return Some(0);
            }
            if self.s.n[node].first != 0 {
                wanted -= self.s.n[node].number + 1;
            }
            of = LOOSE;
            while !self.seek(LOOSE, wanted)? {
                self.take(self.s.n[node].cluster)?;
            }
        }
        Some(self.block_of(self.s.n[of].cluster) + number % (1 << self.s.shift))
    }

    /// A free cluster: the one after `last` if that is one, or the next that there is. One that `leads` has to lead to can
    /// be any, and where that search was is not kept, because what it passed is still for whoever comes next.
    fn find_free(&mut self, last: u32, leads: u32) -> Option<u32> {
        let from = self.work;
        let mut cluster = last + 1;
        loop {
            if self.has(cluster) && self.can_lead(leads, cluster) && self.is_free(cluster)? {
                return Some(cluster);
            }
            if self.s.seen >= self.s.clusters {
                return self.no(Error::Full);
            }
            if self.is_enough(from) && !self.is_split(leads) {
                return self.no(Error::Unfinished);
            }
            if !self.has(self.s.near) {
                self.s.near = 2;
            }
            cluster = self.s.near;
            self.s.near += 1;
            self.s.seen += 1;
        }
    }

    /// Takes one more cluster, and hangs it on what is loose. The first one is for after `last`, or for something new when
    /// that is 0. What is loose is given back by itself if nothing comes of it.
    pub(crate) fn take(&mut self, last: u32) -> Option<()> {
        // Nobody sees what is loose, so its own links can go through anything.
        let own = self.s.n[LOOSE].cluster;
        let (last, leads) = if own != 0 { (own, 0) } else { (last, last) };
        let before = (self.s.near, self.s.seen);
        if self.is_split(leads) {
            self.s.seen = 0;
        }
        let found = self.find_free(last, leads);
        if self.is_split(leads) {
            (self.s.near, self.s.seen) = before;
        }
        let cluster = found?;
        self.hide_count()?;
        let was_solid = self.s.n[LOOSE].solid;
        let solid = if own == 0 { self.is_exfat() } else { was_solid && cluster == own + 1 };
        if was_solid && !solid {
            self.link_row(LOOSE, END)?;
            self.s.n[LOOSE].solid = false;
        }
        // First all that can fail, and then the change.
        for write in [Cell::Read, Cell::Write] {
            if !solid {
                self.cell(cluster, write, END)?;
                if own != 0 {
                    self.cell(own, write, cluster)?;
                }
            }
            self.is_free(cluster)?;
        }
        self.note_use(cluster, true)?;
        let loose = &mut self.s.n[LOOSE];
        if own == 0 {
            loose.first = cluster;
        }
        (loose.number, loose.cluster, loose.solid) = (loose.count, cluster, solid);
        loose.count += 1;
        Some(())
    }

    /// Writes the links of clusters in a row that go on to another one. The card still says that they are in a row, so
    /// nobody reads the table for them yet, and in pieces this goes on where it was.
    fn link_row(&mut self, node: usize, next: u32) -> Option<()> {
        let from = self.work;
        let Node { first, count, .. } = self.s.n[node % NODES];
        let is_loose = node == LOOSE;
        if !is_loose && self.s.linked.0 != first {
            self.s.linked = (first, 0);
        }
        let mut number = if is_loose { 0 } else { self.s.linked.1 };
        while number + 1 < count {
            if !is_loose && self.is_enough(from) {
                return self.no(Error::Unfinished);
            }
            self.cell(first + number, Cell::Write, first + number + 1)?;
            number += 1;
            if !is_loose {
                self.s.linked.1 = number;
            }
        }
        self.cell(first + number, Cell::Write, next).map(drop)
    }

    /// Hangs what is loose on the end of a node, in the plan.
    pub(crate) fn attach(&mut self, node: usize) -> Option<()> {
        let node = node % NODES;
        let new = self.s.n[LOOSE].first;
        if new == 0 {
            return Some(());
        }
        if self.s.n[node].first == 0 {
            self.hand(LOOSE, node);
            return Some(());
        }
        self.seek(node, END)?;
        let (solid, last) = (self.s.n[node].solid, self.s.n[node].cluster);
        if !(solid && self.s.n[LOOSE].solid && new == last + 1) {
            if self.s.n[LOOSE].solid {
                self.link_row(LOOSE, END)?;
            }
            if solid {
                self.link_row(node, new)?;
            } else {
                self.cell(last, Cell::Plan, new)?;
            }
            self.s.n[node].solid = false;
        }
        self.s.n[node].count = self.s.n[node].count.saturating_add(self.s.n[LOOSE].count);
        Some(())
    }

    /// Gives the clusters of one node to another one too, which keeps its entries and its size.
    pub(crate) fn hand(&mut self, from: usize, to: usize) {
        let Node { first, count, cluster, number, solid, .. } = self.s.n[from % NODES];
        let to = &mut self.s.n[to % NODES];
        (to.first, to.count, to.cluster, to.number, to.solid) = (first, count, cluster, number, solid);
    }

    /// Cuts what comes after so many clusters off, and another node gets it. The link that leads there is still to go.
    pub(crate) fn cut(&mut self, node: usize, keeps: u32, rest: usize) -> Option<()> {
        let node = node % NODES;
        let mut number = keeps;
        while self.seek(node, number - 1)? {
            let Node { count, cluster, solid, .. } = self.s.n[node];
            let first = if solid { cluster + 1 } else { self.next_of(cluster)? };
            if number >= count || !self.has(first) {
                break;
            }
            // If not, the node keeps this one too, for when it grows again.
            if self.can_lead(cluster, first) {
                let mut left = ALL;
                if count != ALL {
                    left = count - number;
                    self.s.n[node].count = number;
                }
                self.s.n[rest % NODES] = Node { first, count: left, solid, ..Node::NONE };
                break;
            }
            number += 1;
        }
        Some(())
    }

    /// Frees all that is to be freed. In pieces, whatever the call did before counts too, and the rest is left.
    pub(crate) fn free_all(&mut self) -> Option<()> {
        while self.s.n[FREEING].count > 0 && !self.is_enough(self.s.began) {
            let first = self.s.n[FREEING].first;
            let mut next = 0;
            if self.has(first) {
                self.hide_count()?;
                next = if self.s.n[FREEING].solid { first + 1 } else { self.next_of(first)? };
                // A chain that ends in the air is as long as it goes. Freeing past that would hurt someone else.
                if next != 0 || self.is_exfat() {
                    self.is_free(first)?;
                    self.note_use(first, false)?;
                    self.s.seen = 0;
                    let (start, count) = self.s.linked;
                    if first.wrapping_sub(start) < count {
                        self.s.linked = (0, 0);
                    }
                }
            }
            let has_next = self.has(next);
            let it = &mut self.s.n[FREEING];
            it.first = next;
            if !has_next {
                it.count = 0;
            } else if it.count != ALL {
                it.count -= 1;
            }
        }
        Some(())
    }

    /// Counts what is free, up to the end of the table or of this piece.
    pub(crate) fn count_free(&mut self) -> Option<()> {
        let from = self.work;
        while self.s.counted < self.s.clusters {
            if self.is_enough(from) {
                return self.no(Error::Unfinished);
            }
            self.s.free += u32::from(self.is_free(self.s.counted + 2)?);
            self.s.counted += 1;
        }
        Some(())
    }

    /// Takes the count of free clusters off the card before it stops being true.
    fn hide_count(&mut self) -> Option<()> {
        if self.s.is_count_shown {
            self.write_count(u32::MAX)?;
            self.s.is_count_shown = false;
        }
        Some(())
    }

    pub(crate) fn write_count(&mut self, free: u32) -> Option<()> {
        let near = if self.has(self.s.near) { self.s.near } else { u32::MAX };
        // A call that is stopped in here leaves a count that has to go as well.
        (self.s.is_count_shown, self.s.is_count_right) = (true, false);
        let here = self.change(self.s.count_at)?;
        crate::numbers::put_long(here, 488, free);
        crate::numbers::put_long(here, 492, near);
        self.flush()
    }
}
