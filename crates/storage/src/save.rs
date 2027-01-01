// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Error, File,
    blocks::{BLOCK, Blocks},
    entry::{NewSet, Span},
    file::{Bytes, check_size},
    names::{self, Short},
    shape::{Chain, Shape},
    table::{Freeing, Link, Loose},
    volume::Volume,
    volume::{NEW_FILE, set_place},
};

/// A file on its way to the card, which is there whole once it is finished, and not at all before.
///
/// Until then a file that had this name is as it was. Dropping this gives everything back.
#[must_use = "nothing is saved until it is finished"]
pub struct Save<'v, B> {
    storage: &'v mut Volume<B>,
    shape: Shape,
    name: &'v str,
    target: Target,
    kept: Kept,
    size: u64,
    /// Whether what comes after it goes in pieces again.
    in_pieces: bool,
}

/// The clusters that are of the file by now, and the last of them.
struct Kept {
    chain: Chain,
    last: u32,
}

enum Target {
    New(Span, Short),
    /// The entries of the file that it takes the place of, and what that one leaves.
    Over(Span, Chain),
}

impl<B: Blocks> Volume<B> {
    /// Starts to save a file under this name, new or in the place of the one that has it.
    pub fn save<'v>(&'v mut self, path: &'v str) -> Result<Save<'v, B>, Error> {
        let shape = self.begin()?;
        let result = self.save_target(&shape, path);
        let (name, target) = self.end(result)?;
        let in_pieces = core::mem::take(&mut self.in_pieces);
        let kept = Kept { chain: Chain::NONE, last: 0 };
        Ok(Save { storage: self, shape, name, target, kept, size: 0, in_pieces })
    }

    #[inline(never)]
    fn save_target<'v>(&mut self, shape: &Shape, path: &'v str) -> Result<(&'v str, Target), Error> {
        let (folder, name) = names::split_path(path).ok_or(Error::IsAFolder)?;
        names::check(name)?;
        let mut folder = self.folder(shape, folder, None)?;
        let target = match self.find(shape, folder, name)? {
            Some(found) if found.is_folder() => return Err(Error::IsAFolder),
            Some(found) if found.is_read_only() => return Err(Error::Protected),
            Some(found) if self.check_free(&found.span).is_err() => return Err(Error::InUse),
            Some(found) => Target::Over(found.span, found.leaves(shape)),
            None => {
                let (span, short) = self.make_room(shape, &mut folder, name, None)?;
                Target::New(span, short)
            }
        };
        Ok((name, target))
    }
}

impl<B: Blocks> Save<'_, B> {
    pub(crate) fn card(&mut self) -> &mut B {
        self.storage.card()
    }

    /// Adds bytes to the end. When this is stopped or fails, none of them were added, and it can be called again.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        match self.write_inside(bytes) {
            Ok(()) => Ok(()),
            Err(error) => self.storage.failed(error),
        }
    }

    fn write_inside(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.storage.mounted()?;
        let size = self.size.checked_add(bytes.len() as u64).ok_or(Error::TooLarge)?;
        check_size(&self.shape, size)?;
        let waiting = (self.size % BLOCK as u64) as usize;
        let mut at = self.size - waiting as u64;
        let mut bytes = bytes;
        if waiting > 0 {
            let (first, others) = bytes.split_at(bytes.len().min(BLOCK - waiting));
            // Until the size says so, these do not count.
            self.storage.begun[waiting..waiting + first.len()].copy_from_slice(first);
            if waiting + first.len() < BLOCK {
                self.size = size;
                return Ok(());
            }
            let (block, _) = self.room(at, BLOCK as u64)?;
            self.storage.store_begun(block)?;
            at += BLOCK as u64;
            bytes = others;
        }
        let (mut whole, rest) = bytes.split_at(bytes.len() / BLOCK * BLOCK);
        while !whole.is_empty() {
            let wanted = whole.len() as u64;
            let (block, left) = self.room(at, wanted)?;
            let count = whole.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let (now, others) = whole.split_at(count);
            self.storage.fill(block, 0, Bytes::These(now))?;
            at += now.len() as u64;
            whole = others;
        }
        self.storage.begun[..rest.len()].copy_from_slice(rest);
        self.size = size;
        Ok(())
    }

    /// Reads from another file on the way, to copy it or to change a part of it.
    pub fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let result = match self.storage.mounted() {
            Ok(_) => self.storage.read_inside(&self.shape, file, at, into),
            Err(error) => Err(error),
        };
        match result {
            Ok(count) => Ok(count),
            Err(error) => self.storage.failed(error),
        }
    }

    /// How many bytes it has until now.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Makes a file of what there is until now, and goes on with it. From then on, only what comes after that goes when this
    /// is dropped. It does nothing while the last cluster has room left.
    ///
    /// What is not kept is of no file yet. On a card that is pulled out, nobody ever gives it back, so whoever saves something
    /// large does this now and then, in a place where nobody takes the half of it for the whole.
    pub fn keep(mut self) -> Result<Self, Error> {
        if self.size > 0 && self.size.is_multiple_of(self.shape.cluster()) {
            let result = self.place();
            self.kept = self.storage.end(result)?;
            let (Target::New(span, _) | Target::Over(span, _)) = self.target;
            self.target = Target::Over(span, Chain::NONE);
        }
        Ok(self)
    }

    /// The file is there.
    pub fn finish(mut self) -> Result<(), Error> {
        let result = self.finish_inside();
        self.storage.in_pieces = self.in_pieces;
        self.storage.began = self.storage.cache.work;
        self.storage.end(result)
    }

    fn finish_inside(&mut self) -> Result<(), Error> {
        self.storage.mounted()?;
        let waiting = (self.size % BLOCK as u64) as usize;
        if waiting > 0 {
            let at = self.size - waiting as u64;
            let (block, _) = self.room(at, waiting as u64)?;
            self.storage.begun[waiting..].fill(0);
            self.storage.store_begun(block)?;
        }
        self.place().map(drop)
    }

    fn room(&mut self, at: u64, wanted: u64) -> Result<(u32, u64), Error> {
        let kept = u64::from(self.kept.chain.count) * self.shape.cluster();
        self.storage.new_room(&self.shape, self.kept.last, at - kept, wanted)
    }

    /// Decides that the file has all that there is of it, and gives its clusters.
    fn place(&mut self) -> Result<Kept, Error> {
        let (storage, shape) = (&mut *self.storage, &self.shape);
        storage.trim(shape, shape.clusters_for(self.size) - self.kept.chain.count)?;
        let last = if storage.loose.last == 0 { self.kept.last } else { storage.loose.last };
        let chain = storage.attach(shape, self.kept.chain, self.kept.last)?;
        match self.target {
            Target::Over(span, before) => {
                storage.plan_place(&span, chain, self.size, self.size, true)?;
                storage.decide(before)?;
            }
            Target::New(span, short) => {
                let (mut head, mut stream) = storage.new_entry(shape, NEW_FILE);
                set_place(shape, &mut head, &mut stream, chain, self.size);
                let sum = storage.name_sum(shape, self.name)?;
                let set = NewSet::new(shape, self.name, head, stream, short, sum);
                storage.plan_set(&span, &set)?;
                storage.decide(Chain::NONE)?;
            }
        }
        Ok(Kept { chain, last })
    }
}

impl<B: Blocks> Volume<B> {
    fn store_begun(&mut self, block: u32) -> Result<(), Error> {
        self.cache.forget_blocks(block, 1);
        Ok(self.card.write(block, core::slice::from_ref(&self.begun))?)
    }

    /// Gives back what is loose after so many clusters: a write that was stopped can leave more than there is use for.
    fn trim(&mut self, shape: &Shape, keeps: u32) -> Result<(), Error> {
        self.mend(shape)?;
        let chain = self.loose.chain;
        if chain.count <= keeps {
            return Ok(());
        }
        if keeps == 0 {
            self.freeing = core::mem::replace(&mut self.loose, Loose::NOTHING).given_up();
            return self.free_all(shape);
        }
        let mut last = chain.first;
        for number in 0..keeps - 1 {
            last = self.after(shape, chain, last, number)?.ok_or(Error::Corrupt)?;
        }
        let next = self.after(shape, chain, last, keeps - 1)?.ok_or(Error::Corrupt)?;
        self.freeing = Freeing::of(Chain { first: next, count: chain.count - keeps, solid: chain.solid });
        self.loose = Loose::of(Chain { count: keeps, ..chain }, last);
        if !chain.solid {
            self.write_links(shape, last, 1, Link::End)?;
        }
        self.free_all(shape)
    }
}
