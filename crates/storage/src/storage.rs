// SPDX-License-Identifier: GPL-3.0-only

use core::{num::NonZeroU32, ops::ControlFlow};

use oxiflipper_stays::Stays;

use crate::{
    Error, Name, Stamp,
    blocks::{BLOCK, Block, Blocks},
    cache::Cache,
    entry::{
        ARCHIVE, BITMAP, CARD_LABEL, CASES, ENTRY, ERASED, FOLDER, Found, HIDDEN, LABEL, NewSet, READ_ONLY, Raw,
        SYSTEM, Span, asleep, raw,
    },
    folder::{Folder, set_exfat_place, set_fat_place},
    names::{self, PLAN, from_code_page, to_code_page},
    plan::Plan,
    shape::{Chain, Shape, System, long, partitions, wide},
    table::{Counting, Freeing, Linked, Loose},
};

/// The files of a card.
///
/// It has buffers of about 3 KB, and is made to live in a `static`.
pub struct Storage<B> {
    pub(crate) card: B,
    /// `None` until a card is mounted, and again once it is gone.
    pub(crate) shape: Option<Shape>,
    pub(crate) cache: Cache,
    pub(crate) plan: Plan,
    pub(crate) loose: Loose,
    pub(crate) freeing: Freeing,
    /// How many clusters are free, once someone counted them.
    pub(crate) free: Option<u32>,
    pub(crate) counting: Counting,
    count: Count,
    /// Where to look for free clusters first, and how many before it are known to be in use.
    pub(crate) near: u32,
    pub(crate) seen: u32,
    /// Someone looked for a free cluster everywhere, and there was none.
    pub(crate) is_full: bool,
    /// The block where a plan waits, or why the card has no file for it. While there is one, nobody sees that file.
    pub(crate) note: Result<u32, Error>,
    /// Moves on when a change is done or given up, so that an open file knows when to look again.
    pub(crate) changes: u32,
    /// The file that one user has for itself.
    pub(crate) held: Option<Held>,
    /// How many times one was held, which tells the user from another one.
    pub(crate) holds: u32,
    /// The end of the file that is being saved, which does not fill a block yet. One is saved at a time, and here nobody who
    /// waits for that has to hold it.
    pub(crate) begun: Block,
    /// Moves on when a file gets shorter or other clusters. Until then the clusters that it had stay in their places.
    pub(crate) cuts: u32,
    pub(crate) linked: Linked,
    /// The next cluster of a folder.
    pub(crate) spare: Option<Spare>,
    pub(crate) in_pieces: bool,
    /// What the card had done when the call began.
    pub(crate) began: u32,
    /// Somebody makes the card ready for files.
    pub(crate) is_formatting: bool,
    /// The name of the entry that was read last.
    pub(crate) name: [u16; names::LONGEST_NAME + 1],
    pub(crate) now: Stamp,
}

pub(crate) struct Held {
    pub hold: NonZeroU32,
    pub span: Span,
}

/// A cluster that is taken for a folder, and how many of its blocks are zeros already.
#[derive(Clone, Copy)]
pub(crate) struct Spare {
    pub cluster: u32,
    pub clean: u32,
}

/// What FAT32 itself says about how many clusters are free. It has to go before the next change.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Count {
    Hidden,
    /// A call was dropped while it was written.
    Unsure,
    Shown,
}

/// What there is to know about a file or a folder, besides its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Stays)]
pub struct Info {
    pub is_folder: bool,
    pub is_read_only: bool,
    /// It asks not to be shown.
    pub is_hidden: bool,
    /// In bytes. A folder has none.
    pub size: u64,
    pub modified: Stamp,
}

/// Where a list goes on. It holds until the folder changes. After that, some files can come twice or not at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place(u32);

impl Place {
    pub const START: Self = Self(0);

    /// For whoever has to keep it as a number, such as a program that takes a long list in pieces.
    pub const fn number(self) -> u32 {
        self.0
    }

    /// The place that had this number. Any number is safe: one that is past the end is the end.
    pub const fn at(number: u32) -> Self {
        Self(number)
    }
}

pub struct Entry<'a> {
    pub name: Name<'a>,
    pub info: Info,
    /// To start a list with this one.
    pub place: Place,
}

/// In bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    pub free: u64,
}

impl Info {
    fn of(found: &Found) -> Self {
        let attributes = found.attributes();
        Self {
            is_folder: found.is_folder(),
            is_read_only: attributes & READ_ONLY != 0,
            is_hidden: attributes & HIDDEN != 0,
            size: if found.is_folder() { 0 } else { found.size() },
            modified: found.modified(),
        }
    }
}

impl<B: Blocks> Storage<B> {
    pub const fn new(card: B) -> Self {
        Self {
            card,
            shape: None,
            cache: Cache::new(),
            plan: Plan::new(),
            loose: Loose::NOTHING,
            freeing: Freeing::NOTHING,
            free: None,
            counting: Counting::NOTHING,
            count: Count::Hidden,
            near: 0,
            seen: 0,
            is_full: false,
            note: Err(Error::NotFound),
            changes: 0,
            held: None,
            holds: 0,
            begun: [0; BLOCK],
            cuts: 0,
            linked: Linked::NOTHING,
            spare: None,
            in_pieces: false,
            began: 0,
            is_formatting: false,
            name: [0; names::LONGEST_NAME + 1],
            now: Stamp::EARLIEST,
        }
    }

    /// The card itself, for what is not about files. Whoever writes to it unmounts before, and mounts again after.
    pub fn card(&mut self) -> &mut B {
        &mut self.card
    }

    /// Whether somebody [holds](Self::hold) a file.
    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// The date that files get from now on.
    pub fn set_now(&mut self, now: Stamp) {
        self.now = now;
    }

    /// Whether the calls from now on are short. One that takes long then does a part, gives [`Error::Unfinished`], and goes
    /// on from there when it is called again. Others can use the card in between: that hurts neither, and until the last
    /// part nothing of it can be seen, except in a [`Storage::write`] far past the end of a file.
    ///
    /// Two calls hold the card for as long as they take: a [`Save`](crate::Save), and [`Storage::unmount`]. To find a name
    /// takes as long as its folder is.
    pub fn in_pieces(&mut self, in_pieces: bool) {
        self.in_pieces = in_pieces;
    }

    pub(crate) const fn is_in_pieces(&self) -> bool {
        B::IS_SHARED && self.in_pieces
    }

    /// The cluster that a call left when it was short.
    pub(crate) const fn spare(&self) -> Option<Spare> {
        if B::IS_SHARED { self.spare } else { None }
    }

    /// Whether clusters are left to give back, as those of a large file that is deleted already. The next call that
    /// changes something does that first, so it is faster when somebody did it before with [`Storage::tidy`].
    pub fn has_more(&self) -> bool {
        !self.freeing.is_empty() || !self.loose.is_empty()
    }

    /// Gives clusters back, in pieces some of them.
    pub async fn tidy(&mut self) -> Result<(), Error> {
        self.began = self.cache.work;
        let result = self.settle().await;
        self.end(result).await
    }

    pub(crate) fn mounted(&self) -> Result<Shape, Error> {
        self.shape.ok_or(if self.is_formatting { Error::InUse } else { Error::Gone })
    }

    /// Finds the files of the card that is in the slot, and completes the change that the power cut short, if there
    /// was one.
    ///
    /// This knows nothing of what was mounted before, because the card may have been in another device since. What a
    /// dropped call left on it is completed by [`Storage::unmount`], if that came first. If not, it is as after a
    /// power cut.
    pub async fn mount(&mut self) -> Result<System, Error> {
        self.forget_card();
        self.card.start().await?;
        let mounted = self.find_system().await;
        if mounted.is_err() {
            self.forget_card();
        }
        mounted
    }

    pub(crate) async fn find_system(&mut self) -> Result<System, Error> {
        let slot = self.cache.load(&mut self.card, 0).await?;
        let first = self.cache.get(slot);
        let mut shape = Shape::new(first, 0, self.card.count());
        for at in partitions(first).into_iter().filter(|&at| at > 0) {
            if shape.is_none() && at < self.card.count() {
                let slot = self.cache.load(&mut self.card, at).await?;
                shape = Shape::new(self.cache.get(slot), at, self.card.count());
            }
        }
        let mut shape = shape.ok_or(Error::Unknown)?;
        if shape.is_exfat() {
            self.find_tables(&mut shape).await?;
        }
        self.read_count(&mut shape).await?;
        self.find_note(&shape).await?;
        // From here on, dropping this is like dropping any other call.
        self.shape = Some(shape);
        match self.settle().await {
            // A card that no longer takes a write is still good to read from.
            Ok(()) | Err(Error::Damaged) => Ok(shape.system),
            Err(error) => Err(error),
        }
    }

    /// Looks for the hidden file, and for the change that waits in it.
    async fn find_note(&mut self, shape: &Shape) -> Result<(), Error> {
        let Some(found) = self.find(shape, Folder::root(shape), PLAN).await? else { return Ok(()) };
        // Something else can have its name, and that is a file like any other.
        self.note = Err(Error::NoLog);
        let chain = found.chain(shape).unwrap_or(Chain::NONE);
        if chain.first == 0 || found.size() != BLOCK as u64 || found.is_folder() {
            return Ok(());
        }
        let result = self.recall(shape, shape.block_of(chain.first)).await;
        if result == Err(Error::Damaged) {
            // What cannot be read cannot be completed, but the rest of the card can still be used.
            self.plan.clear();
            self.note = Err(Error::NoLog);
            return Ok(());
        }
        result
    }

    /// The bitmap and the large letters of exFAT, which are files without a name in the root.
    async fn find_tables(&mut self, shape: &mut Shape) -> Result<(), Error> {
        let mut walk = self.walk(shape, Folder::root(shape), 0).await?;
        while let Some((block, at)) = self.step(shape, &mut walk).await? {
            let slot = self.cache.load(&mut self.card, block).await?;
            let entry = raw(self.cache.get(slot), at);
            let length = wide(&entry, 24);
            let count = shape.clusters_for(length);
            let chain = Chain { first: long(&entry, 20), count, solid: false };
            match entry[0] {
                0 => break,
                BITMAP if entry[1] & 1 == 0 => {
                    if length < u64::from(shape.clusters.div_ceil(8)) || !shape.has(chain.first) {
                        return Err(Error::Corrupt);
                    }
                    // Everyone writes it in a row, and reading it is a lot faster when that is so.
                    for number in 0..count.saturating_sub(1) {
                        let cluster = chain.first + number;
                        if self.after(shape, chain, cluster, number).await? != Some(cluster + 1) {
                            return Err(Error::Corrupt);
                        }
                    }
                    shape.bitmap = shape.block_of(chain.first);
                }
                CASES if shape.has(chain.first) => {
                    shape.letters = chain;
                    shape.letters_length = u32::try_from(length).unwrap_or(0).min(0x2_0000);
                }
                _ => {}
            }
        }
        if shape.bitmap == 0 { Err(Error::Corrupt) } else { Ok(()) }
    }

    pub(crate) fn forget_card(&mut self) {
        self.shape = None;
        self.cache.forget();
        self.plan.clear();
        (self.loose, self.freeing) = (Loose::NOTHING, Freeing::NOTHING);
        (self.free, self.count, self.near) = (None, Count::Hidden, 0);
        (self.is_full, self.note) = (false, Err(Error::NotFound));
        self.held = None;
        (self.counting, self.seen) = (Counting::NOTHING, 0);
        (self.linked, self.spare, self.is_formatting) = (Linked::NOTHING, None, false);
        self.changes = self.changes.wrapping_add(1);
    }

    /// FAT32 keeps how many clusters are free.
    async fn read_count(&mut self, shape: &mut Shape) -> Result<(), Error> {
        let Some(at) = shape.count_at else { return Ok(()) };
        let slot = self.cache.load(&mut self.card, at).await?;
        let here = self.cache.get(slot);
        if long(here, 0) != COUNT_MARKS.0 || long(here, 484) != COUNT_MARKS.1 {
            shape.count_at = None;
            return Ok(());
        }
        let (free, near) = (long(here, 488), long(here, 492));
        self.near = near;
        if free <= shape.clusters {
            self.count = Count::Shown;
            // A computer marks the card while it uses it. When it did not get to clean that up, the count is old.
            let slot = self.cache.load(&mut self.card, shape.table).await?;
            let was_left_well = long(self.cache.get(slot), 4) & 0x0c00_0000 == 0x0c00_0000;
            self.free = was_left_well.then_some(free);
        }
        Ok(())
    }

    /// Takes the count of free clusters off the card before it stops being true. [`Storage::rest`] puts it back.
    pub(crate) async fn hide_count(&mut self, shape: &Shape) -> Result<(), Error> {
        if self.count != Count::Hidden {
            self.write_count(shape, u32::MAX).await?;
            self.count = Count::Hidden;
        }
        Ok(())
    }

    async fn write_count(&mut self, shape: &Shape, free: u32) -> Result<(), Error> {
        let Some(at) = shape.count_at else { return Ok(()) };
        self.count = Count::Unsure;
        let near = if shape.has(self.near) { self.near } else { u32::MAX };
        let slot = self.cache.load(&mut self.card, at).await?;
        let here = self.cache.change(slot);
        here[488..492].copy_from_slice(&free.to_le_bytes());
        here[492..496].copy_from_slice(&near.to_le_bytes());
        Ok(self.cache.store(&mut self.card, slot, at).await?)
    }

    /// Completes what the last call left, and lets go of the card, for the person to take it out or for a computer to
    /// use it. From then on every call gives [`Error::Gone`], until [`Storage::mount`]. When this gives an error, the
    /// card is let go of too, and it is as after a power cut.
    pub async fn unmount(&mut self) -> Result<(), Error> {
        self.in_pieces = false;
        let result = self.rest().await;
        self.forget_card();
        result
    }

    /// Completes what a dropped call left, and leaves the count of what is free on the card. For when nobody has used
    /// the card for a while.
    pub async fn rest(&mut self) -> Result<(), Error> {
        self.began = self.cache.work;
        let result = self.rest_inside().await;
        self.end(result).await
    }

    async fn rest_inside(&mut self) -> Result<(), Error> {
        self.settle().await?;
        let shape = self.mounted()?;
        if !self.has_more()
            && let Some(Spare { cluster, .. }) = self.spare()
        {
            self.spare = None;
            self.freeing.step = Some((cluster, 1, Chain::NONE));
            self.free_all(&shape).await?;
        }
        if self.has_more() {
            return Err(Error::Unfinished);
        }
        if let Some(free) = self.free
            && self.count != Count::Shown
            && shape.count_at.is_some()
            && !self.card.is_locked()
        {
            self.write_count(&shape, free).await?;
            self.count = Count::Shown;
        }
        Ok(())
    }

    /// Starts a call that only reads. A card that no longer takes a write is still good to read from.
    pub(crate) async fn begin_to_read(&mut self) -> Result<Shape, Error> {
        self.began = self.cache.work;
        match self.finish_plan().await {
            Ok(_) | Err(Error::Damaged | Error::Corrupt) => self.mounted(),
            Err(error) => self.failed(error),
        }
    }

    /// Starts a call that changes something.
    pub(crate) async fn begin(&mut self) -> Result<Shape, Error> {
        self.began = self.cache.work;
        let result = self.begin_inside().await;
        match result {
            Ok(shape) => Ok(shape),
            Err(error) => self.failed(error),
        }
    }

    async fn begin_inside(&mut self) -> Result<Shape, Error> {
        if self.shape.is_some() && self.card.is_locked() {
            return Err(Error::Locked);
        }
        self.settle().await?;
        let shape = self.mounted()?;
        if self.has_more() {
            return Err(Error::Unfinished);
        }
        if self.note.is_err() {
            match self.make_note(&shape).await {
                // A card that is full, or that has something else with that name, still has to let a person delete it.
                // [`Storage::decide`] refuses what cannot go on without the file.
                Err(error @ (Error::Full | Error::FolderFull)) => self.note = Err(error),
                Err(Error::Exists) => self.note = Err(Error::NoLog),
                result => result?,
            }
            self.settle().await?;
        }
        Ok(shape)
    }

    /// Ends a call, whatever came of it.
    pub(crate) async fn end<T>(&mut self, result: Result<T, Error>) -> Result<T, Error> {
        let settled = if matches!(result, Err(Error::Gone)) { Ok(()) } else { self.settle().await };
        match (result, settled) {
            (Err(error), _) | (Ok(_), Err(error)) => self.failed(error),
            (Ok(value), Ok(())) => Ok(value),
        }
    }

    pub(crate) fn failed<T>(&mut self, error: Error) -> Result<T, Error> {
        // When no card is mounted there is nothing to forget, and whoever makes one ready goes on with it.
        if error == Error::Gone && self.shape.is_some() {
            self.forget_card();
        }
        Err(error)
    }

    async fn make_note(&mut self, shape: &Shape) -> Result<(), Error> {
        let mut root = Folder::root(shape);
        let (span, short) = self.make_room(shape, &mut root, PLAN, None).await?;
        let (cluster, _) = self.take(shape, 0, 1).await?;
        let block = shape.block_of(cluster);
        self.cache.forget_blocks(block, 1);
        self.card.zero(block, 1).await?;
        let (mut head, mut stream) = self.new_entry(shape, HIDDEN | SYSTEM);
        set_place(shape, &mut head, &mut stream, self.loose.chain, BLOCK as u64);
        let sum = self.name_sum(shape, PLAN).await?;
        self.plan_set(&span, &NewSet::new(shape, PLAN, head, stream, short, sum)).await?;
        self.decide(Chain::NONE)?;
        // It is there from here on, also when this is dropped, and then the next call completes it.
        self.note = Ok(block);
        self.settle().await
    }

    /// The entries of a new file, with its dates and without a place.
    pub(crate) fn new_entry(&self, shape: &Shape, attributes: u8) -> (Raw, Raw) {
        let (mut head, mut stream) = ([0; ENTRY], [0; ENTRY]);
        let now = self.now.packed().to_le_bytes();
        if shape.is_exfat() {
            head[4] = attributes;
            for at in [8, 12, 16] {
                head[at..at + 4].copy_from_slice(&now);
            }
            set_exfat_place(&mut stream, Chain::NONE, 0, 0);
        } else {
            head[11] = attributes;
            head[14..18].copy_from_slice(&now);
            head[18..20].copy_from_slice(&now[2..]);
            head[22..26].copy_from_slice(&now);
        }
        (head, stream)
    }

    /// The file or folder at a path.
    pub(crate) async fn at(&mut self, shape: &Shape, path: &str) -> Result<Found, Error> {
        let (folder, name) = names::split_path(path).ok_or(Error::IsAFolder)?;
        let folder = self.folder(shape, folder, None).await?;
        self.find(shape, folder, name).await?.ok_or(Error::NotFound)
    }

    pub async fn stat(&mut self, path: &str) -> Result<Info, Error> {
        let shape = self.begin_to_read().await?;
        if names::split_path(path).is_none() {
            let modified = Stamp::EARLIEST;
            return Ok(Info { is_folder: true, is_read_only: false, is_hidden: false, size: 0, modified });
        }
        match self.at(&shape, path).await {
            Ok(found) => Ok(Info::of(&found)),
            Err(error) => self.failed(error),
        }
    }

    /// Goes through a folder, in the order of the card, from a place on. `each` breaks when it has no use for an
    /// entry anymore, and the list then goes on with that same entry from the place that this gives. `None` is the
    /// end of the folder.
    pub async fn list(
        &mut self,
        path: &str,
        from: Place,
        each: &mut dyn FnMut(Entry<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        let shape = self.begin_to_read().await?;
        match self.list_inside(&shape, path, from, each).await {
            Ok(place) => Ok(place),
            Err(error) => self.failed(error),
        }
    }

    async fn list_inside(
        &mut self,
        shape: &Shape,
        path: &str,
        from: Place,
        each: &mut dyn FnMut(Entry<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        let folder = self.folder(shape, path, None).await?;
        let mut walk = self.walk(shape, folder, from.0).await?;
        while let Some(found) = self.next(shape, &mut walk).await? {
            let place = Place(found.index);
            let name = Name(&self.name[..found.letters.into()]);
            if each(Entry { name, info: Info::of(&found), place }).is_break() {
                return Ok(Some(place));
            }
        }
        Ok(None)
    }

    /// Makes a folder. The one it is in has to be there.
    pub async fn make_folder(&mut self, path: &str) -> Result<(), Error> {
        let shape = self.begin().await?;
        let result = self.make_folder_inside(&shape, path).await;
        self.end(result).await
    }

    async fn make_folder_inside(&mut self, shape: &Shape, path: &str) -> Result<(), Error> {
        let (folder, name) = names::split_path(path).ok_or(Error::Exists)?;
        names::check(name)?;
        let mut folder = self.folder(shape, folder, None).await?;
        let (span, short) = self.make_room(shape, &mut folder, name, None).await?;
        let cluster = self.take_clean(shape, 0, false).await?;
        let (mut head, mut stream) = self.new_entry(shape, FOLDER);
        set_place(shape, &mut head, &mut stream, self.loose.chain, shape.cluster());
        if !shape.is_exfat() {
            // A folder of FAT starts with itself and with the one it is in, and has no size.
            head[28..32].fill(0);
            let block = shape.block_of(cluster);
            let slot = self.cache.blank();
            let here = self.cache.change(slot);
            let (own, rest) = here.split_at_mut(ENTRY);
            own.copy_from_slice(&head);
            own[..11].copy_from_slice(b".          ");
            let above = &mut rest[..ENTRY];
            above.copy_from_slice(&head);
            above[..11].copy_from_slice(b"..         ");
            set_above(above, above_of(&folder));
            self.cache.store(&mut self.card, slot, block).await?;
        }
        let sum = self.name_sum(shape, name).await?;
        self.plan_set(&span, &NewSet::new(shape, name, head, stream, short, sum)).await?;
        self.decide(Chain::NONE)
    }

    /// Deletes a file, or a folder that has nothing in it.
    pub async fn delete(&mut self, path: &str) -> Result<(), Error> {
        let shape = self.begin().await?;
        let result = self.delete_inside(&shape, path).await;
        self.end(result).await
    }

    async fn delete_inside(&mut self, shape: &Shape, path: &str) -> Result<(), Error> {
        let found = self.at(shape, path).await?;
        self.check_free(&found.span)?;
        if found.is_read_only() {
            return Err(Error::Protected);
        }
        if found.is_folder() {
            let mut walk = self.walk(shape, Folder::of(&found, shape)?, 0).await?;
            if self.next(shape, &mut walk).await?.is_some() {
                return Err(Error::NotEmpty);
            }
        }
        self.plan_erase(&found.span).await?;
        self.decide(found.leaves(shape))
    }

    /// Gives a file or folder another name, in the same folder or in another one. Nothing may have that name yet.
    pub async fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        let shape = self.begin().await?;
        let result = self.rename_inside(&shape, from, to, false).await;
        self.end(result).await
    }

    /// As [`Storage::rename`], for a file that may take the place of another file.
    pub async fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        let shape = self.begin().await?;
        let result = self.rename_inside(&shape, from, to, true).await;
        self.end(result).await
    }

    async fn rename_inside(&mut self, shape: &Shape, from: &str, to: &str, replaces: bool) -> Result<(), Error> {
        let (from_folder, from_name) = names::split_path(from).ok_or(Error::Inside)?;
        let (to_folder, name) = names::split_path(to).ok_or(Error::Exists)?;
        names::check(name)?;
        let from_folder = self.folder(shape, from_folder, None).await?;
        let found = self.find(shape, from_folder, from_name).await?.ok_or(Error::NotFound)?;
        self.check_free(&found.span)?;
        let mut folder = self.folder(shape, to_folder, Some(found.span)).await?;
        let chain = found.chain(shape)?;
        let mut over = None;
        if replaces {
            over = self.find(shape, folder, name).await?.filter(|over| over.span != found.span);
        }
        if let Some(over) = over {
            self.check_free(&over.span)?;
            if over.is_folder() || found.is_folder() {
                return Err(Error::IsAFolder);
            }
            if over.is_read_only() {
                return Err(Error::Protected);
            }
            self.plan_place(&over.span, chain, found.size(), found.valid(), true).await?;
            // From here on, two names lead to the same clusters, and whoever deletes one hurts the other.
            self.plan.turns_here();
            self.plan_erase(&found.span).await?;
            return self.decide(over.leaves(shape));
        }
        let (span, short) = self.make_room(shape, &mut folder, name, Some(&found)).await?;
        let sum = self.name_sum(shape, name).await?;
        self.plan_set(&span, &NewSet::new(shape, name, found.head, found.stream, short, sum)).await?;
        self.plan.turns_here();
        self.plan_erase(&found.span).await?;
        if found.is_folder() && !shape.is_exfat() && above_of(&folder) != above_of(&from_folder) {
            let block = shape.block_of(Folder::of(&found, shape)?.chain.first);
            let slot = self.cache.load(&mut self.card, block).await?;
            let mut above = raw(self.cache.get(slot), ENTRY);
            if above.starts_with(b"..") {
                set_above(&mut above, above_of(&folder));
                self.plan.write(block, ENTRY + 20, &above[20..28])?;
            }
        }
        self.decide(Chain::NONE)
    }

    /// How large the card is, and how much of it is free. The first time this can take seconds, because it reads the
    /// whole table.
    pub async fn space(&mut self) -> Result<Space, Error> {
        let shape = self.begin_to_read().await?;
        let free = match self.settle().await {
            Ok(()) if self.has_more() => Err(Error::Unfinished),
            // A card that no longer takes a write has room all the same.
            Ok(()) | Err(Error::Damaged | Error::Corrupt) => self.count_free(&shape).await,
            Err(error) => Err(error),
        };
        match free {
            Ok(free) => {
                let bytes = |clusters| u64::from(clusters) * shape.cluster();
                let free = free + u32::from(self.spare().is_some());
                Ok(Space { total: bytes(shape.clusters), free: bytes(free) })
            }
            Err(error) => self.failed(error),
        }
    }

    pub fn system(&self) -> Option<System> {
        self.shape.map(|shape| shape.system)
    }

    /// The name of the card. It is empty when it has none.
    pub async fn label(&mut self) -> Result<Name<'_>, Error> {
        let shape = self.begin_to_read().await?;
        let place = match self.label_place(&shape, false).await {
            Ok(place) => place,
            Err(error) => return self.failed(error),
        };
        let mut length = 0;
        if let Some(entry) = place.and_then(|place| place.entry) {
            if shape.is_exfat() {
                length = usize::from(entry[1]).min(LONGEST_LABEL);
                for (letter, &pair) in self.name.iter_mut().zip(entry[2..].as_chunks().0.iter().take(length)) {
                    *letter = u16::from_le_bytes(pair);
                }
            } else {
                length = entry[..LONGEST_LABEL].iter().rposition(|&letter| letter != b' ').map_or(0, |last| last + 1);
                for (letter, &byte) in self.name.iter_mut().zip(&entry[..length]) {
                    *letter = from_code_page(byte);
                }
            }
        }
        Ok(Name(&self.name[..length]))
    }

    /// Gives the card a name, of 11 letters at most. FAT has fewer letters than exFAT, and only large ones. An empty
    /// one takes the name away.
    pub async fn set_label(&mut self, label: &str) -> Result<(), Error> {
        let shape = self.begin().await?;
        let result = self.set_label_inside(&shape, label).await;
        self.end(result).await
    }

    async fn set_label_inside(&mut self, shape: &Shape, label: &str) -> Result<(), Error> {
        let label = label.trim_end();
        let mut entry = label_entry(shape.is_exfat(), label)?;
        let Some(place) = self.label_place(shape, !label.is_empty()).await? else { return Ok(()) };
        if label.is_empty() {
            let first = place.entry.map_or(0, |entry| entry[0]);
            self.plan.write(place.block, place.at, &[asleep(first, shape.is_exfat())])?;
        } else {
            if !shape.is_exfat() {
                entry[22..26].copy_from_slice(&self.now.packed().to_le_bytes());
            }
            self.plan.write(place.block, place.at, &entry)?;
        }
        self.decide(Chain::NONE)
    }
}

pub(crate) const COUNT_MARKS: (u32, u32) = (0x4161_5252, 0x6141_7272);
const LONGEST_LABEL: usize = 11;

/// The entry of the root that has the name of the card.
pub(crate) fn label_entry(is_exfat: bool, label: &str) -> Result<Raw, Error> {
    let mut entry = [0; ENTRY];
    if label.encode_utf16().count() > LONGEST_LABEL || label.contains(|letter| letter < ' ') {
        return Err(Error::BadName);
    }
    if is_exfat {
        entry[0] = CARD_LABEL;
        for (pair, letter) in entry[2..].as_chunks_mut().0.iter_mut().zip(label.encode_utf16()) {
            *pair = letter.to_le_bytes();
        }
        entry[1] = label.encode_utf16().count() as u8;
        return Ok(entry);
    }
    entry[..LONGEST_LABEL].fill(b' ');
    entry[11] = LABEL;
    for (byte, letter) in entry.iter_mut().zip(label.chars()) {
        let large = letter.to_uppercase().next().unwrap_or(letter);
        let fits = !"\"*+,./:;<=>?[\\]|".contains(large);
        *byte = to_code_page(large).filter(|_| fits).ok_or(Error::BadName)?;
    }
    if entry[0] == ERASED {
        entry[0] = 0x05;
    }
    Ok(entry)
}

/// Says in the entries of a new file where it is.
pub(crate) fn set_place(shape: &Shape, head: &mut Raw, stream: &mut Raw, chain: Chain, size: u64) {
    if shape.is_exfat() {
        set_exfat_place(stream, chain, size, size);
    } else {
        set_fat_place(head, chain, size);
    }
}

/// How a folder of FAT calls the one it is in: by its first cluster, and the root is always 0.
fn above_of(folder: &Folder) -> u32 {
    if folder.home.is_some() { folder.chain.first } else { 0 }
}

fn set_above(entry: &mut [u8], cluster: u32) {
    entry[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
    entry[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
}

/// What a file gets when it is new.
pub(crate) const NEW_FILE: u8 = ARCHIVE;
