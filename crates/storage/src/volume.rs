// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_stays::Stays;

use crate::{
    Error, File, Format, Name, Stamp,
    blocks::{BLOCK, Block, Blocks},
    cache::{SLOTS, Slot},
    folder::{BITMAP, HIDDEN, READ_ONLY, Raw, Short, Span},
    numbers::{long, wide, word},
    plan::{NOTHING, Stage},
    table::{ALL, BEFORE, CASES, FILE, FOLDER, FREEING, LOOSE, NODES, Node, ROOT, SAVING},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Fat12,
    Fat16,
    Fat32,
    ExFat,
}

/// The files of a card. What it can do is an [`Act`], and [`Volume::act`] comes back when the card is done. Whoever has
/// others that go on meanwhile asks through a [`Storage`](crate::Storage).
///
/// It has buffers of about 4 KB, and is made to live in a `static`.
///
/// What is used most comes first and the buffers last, here and in [`State`]: the chip reaches the first 124 bytes of a
/// thing with half an instruction, and nothing past 4 KB without three of them.
#[repr(C)]
pub struct Volume<B> {
    /// Why the last function that gave `None` did.
    pub(crate) error: Error,
    pub(crate) in_pieces: bool,
    /// Somebody makes the card ready for files.
    pub(crate) is_formatting: bool,
    pub(crate) s: State,
    /// What the card had done in all, as it takes the time of whoever waits. It goes round.
    pub(crate) work: u32,
    /// Moves on when a change is decided or given up, so that an open file knows when to look again.
    pub(crate) changes: u32,
    /// Moves on when a file gets shorter or other clusters. Until then the clusters that it had stay in their places.
    pub(crate) cuts: u32,
    /// How many times a file was held, which tells the user from another one.
    pub(crate) holds: u32,
    pub(crate) now: Stamp,
    pub(crate) card: B,
    /// The name that is looked for or made, or else the one of the entry that was read last.
    pub(crate) name: [u16; 256],
    pub(crate) blocks: [Block; SLOTS],
}

/// What is about the card that is mounted. All of it is zeros when none is.
#[repr(C)]
pub(crate) struct State {
    pub is_exfat: bool,
    pub is_mounted: bool,
    pub stage: Stage,
    /// So many free entries in a row are needed, and `room` has the ones that were found.
    pub needed: u8,
    /// Whether the count of FAT32 has to go before the next change, and whether it is the right one.
    pub is_count_shown: bool,
    pub is_count_right: bool,
    pub no_note: Error,
    pub system: System,
    /// Whose the name in the volume is, and then whether the entry that was read last has it too.
    pub is_wanted: bool,
    pub is_same: bool,

    /// How many blocks a cluster has, as a power of two.
    pub shift: u32,
    pub clusters: u32,
    pub wanted_length: usize,
    /// The block where a plan waits. When it is 0 the card has no file for it, and `no_note` is why.
    pub note: u32,
    pub slot: usize,
    /// A cluster that is taken for a folder, and how many of its blocks are zeros.
    pub spare: u32,
    pub clean: u32,
    /// Where to look for free clusters, and how many before it are known to be in use.
    pub near: u32,
    pub seen: u32,
    /// How many clusters are free among so many that were counted.
    pub free: u32,
    pub counted: u32,
    pub index: u32,
    pub here: u32,
    /// Where FAT32 keeps a count of what is free, or 0.
    pub count_at: u32,
    /// Where exFAT marks the clusters in use.
    pub bitmap: u32,
    pub serial: u32,
    /// How many bits a cell of the table has, in fours, and which of them are ours.
    pub width: u32,
    pub mask: u32,
    pub table: u32,
    pub table_length: u32,
    pub tables: u32,
    /// Where cluster 2, the first, is.
    pub heap: u32,
    pub held: u32,
    pub n: [Node; NODES],

    /// The entries of the file that was found last: where they are, the first two, and one that somebody changes.
    pub span: Span,
    pub e: [Raw; 4],
    pub room: Span,
    pub label: Span,
    pub first_index: u32,
    pub letters_found: usize,

    pub slots: [Slot; SLOTS],
    pub turn: u32,
    /// Of clusters in a row, the first, and how many have their links in the table already.
    pub linked: (u32, u32),
    /// What the card had done when the call began.
    pub began: u32,
    pub fixed_root: u32,
    pub letters_length: u32,
    pub held_span: Span,
    /// A folder that a path may not go through, and the one file that may have the wanted name.
    pub barred: Span,
    pub short: Short,
    /// Which of its numbers other files have.
    pub taken_names: u32,
    /// How many of them were tried before.
    pub tried: u32,

    /// What is being saved has no entries yet.
    pub is_new: bool,
    pub plan: Block,
}

impl State {
    pub const NOTHING: Self = Self {
        is_exfat: false,
        is_mounted: false,
        is_wanted: false,
        is_same: false,
        system: System::Fat12,
        width: 0,
        mask: 0,
        shift: 0,
        table: 0,
        table_length: 0,
        tables: 0,
        heap: 0,
        clusters: 0,
        fixed_root: 0,
        count_at: 0,
        is_count_shown: false,
        is_count_right: false,
        serial: 0,
        bitmap: 0,
        letters_length: 0,
        slots: [Slot::NOTHING; SLOTS],
        slot: 0,
        turn: 0,
        free: 0,
        counted: 0,
        near: 0,
        seen: 0,
        linked: (0, 0),
        spare: 0,
        clean: 0,
        began: 0,
        plan: NOTHING,
        stage: Stage::Open,
        note: 0,
        no_note: Error::Gone,
        held: 0,
        held_span: Span::NONE,
        index: 0,
        here: 0,
        wanted_length: 0,
        barred: Span::NONE,
        needed: 0,
        room: Span::NONE,
        short: Short::NONE,
        taken_names: 0,
        tried: 0,
        first_index: 0,
        span: Span::NONE,
        e: [[0; 32]; 4],
        n: [Node::NONE; NODES],
        is_new: false,
        letters_found: 0,
        label: Span::NONE,
    };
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

impl Info {
    /// For a place that gets one.
    pub const NOTHING: Self =
        Self { is_folder: false, is_read_only: false, is_hidden: false, size: 0, modified: Stamp::EARLIEST };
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

/// What a caller does with each entry of a list. It breaks when it has no use for one, and the list goes on from there.
pub type Each<'a> = &'a mut dyn FnMut(Entry<'_>) -> ControlFlow<()>;

/// One thing to do with the card. What it gives goes to a place of the caller, and counts only after `Ok`.
pub enum Act<'a> {
    /// Finds the files of the card in the slot, and completes the change that the power cut short, if there was one.
    ///
    /// This knows nothing of what was mounted before, because the card may have been in another device since. What a
    /// stopped act left on it is completed by [`Act::Unmount`], if that came first. If not, it is as after a power cut.
    Mount,
    /// Completes what the last act left, and lets go of the card, for the person to take it out or for a computer to use
    /// it. From then on everything gives [`Error::Gone`], until [`Act::Mount`]. When this gives an error, the card is let
    /// go of too, and it is as after a power cut.
    Unmount,
    /// Completes what a stopped act left, and leaves the count of what is free on the card. For when nobody has used the
    /// card for a while.
    Rest,
    /// Gives clusters back, in pieces some of them.
    Tidy,
    /// Begins to delete everything on the card, and to make it ready for files with [`Act::GoOnFormatting`]. The name of the
    /// card is as in [`Act::SetLabel`], and the serial any number that another card is not likely to have.
    ///
    /// Nothing on the card changes yet, but it is no longer mounted. From here to the last step, acts about files give
    /// [`Error::InUse`] and hurt nothing. Whoever gives it up mounts the card again.
    ///
    /// After any error no card is mounted, except after [`Error::InUse`], which says that somebody [holds](Act::Hold) a
    /// file. With [`Error::BadName`], which is about the label, and with [`Error::Locked`], nothing on it has changed.
    StartFormat(&'a str, u32, &'a mut Format),
    /// Does the next step, which is short [in pieces](Volume::in_pieces), until the format says that it is done. Then the card
    /// is mounted. One that was stopped is done again by the next. After someone else mounted a card, let go of it or began to
    /// format it, it is [`Error::Changed`], because it can be another one.
    ///
    /// When this is stopped, or the power goes, the card is either ready or has no file system at all.
    GoOnFormatting(&'a mut Format),

    Stat(&'a str, &'a mut Info),
    /// Goes through a folder, in the order of the card, from a place on. When the one who gets the entries breaks, the list
    /// goes on with that same entry from the place that this leaves. `None` is the end of the folder.
    List(&'a str, &'a mut Option<Place>, Each<'a>),
    /// The first time this can take seconds, because it reads the whole table.
    Space(&'a mut Space),
    /// Gives how many letters the name of the card has, for [`Volume::name`]. There are none when it has no name.
    Label(&'a mut usize),
    Open(&'a str, &'a mut File),
    /// Opens a file for one user alone. Until that one [lets it go](Volume::let_go) or the card is gone, nobody else can
    /// open, read, change, rename or delete it: they get [`Error::InUse`], also with a [`File`] from before. It still is in
    /// the lists. One file can be held at a time.
    Hold(&'a str, &'a mut File),
    /// Reads from a place of a file. Gives how much there was, which is less than the room only at its end.
    Read(&'a mut File, u64, &'a mut [u8], &'a mut usize),

    /// The one it is in has to be there.
    MakeFolder(&'a str),
    /// Deletes a file, or a folder that has nothing in it.
    Delete(&'a str),
    /// Gives a file or folder another name, in the same folder or in another one. Nothing may have that name yet.
    Rename(&'a str, &'a str),
    /// As [`Act::Rename`], for a file that may take the place of another file.
    Replace(&'a str, &'a str),
    /// Gives the card a name, of 11 letters at most. FAT has fewer letters than exFAT, and only large ones. An empty one
    /// takes the name away.
    SetLabel(&'a str),
    /// Makes a file with nothing in it. For one that is complete from the start, there is [`Act::Save`].
    Create(&'a str),
    /// Writes to a place of a file, and gives how much of it that was.
    ///
    /// All that comes after what the file has goes in one act, whole or not at all, and a gap before it becomes zeros. Over
    /// what the file has already, it ends with the block, because that is what the card can change as one. It then has to
    /// be asked again for the rest, and it does not touch the date of the file.
    ///
    /// In pieces, a gap of more than 8 KB closes from its start, and what is closed stays so. When it is past the end, the
    /// file has grown by that much.
    Write(&'a mut File, u64, &'a [u8], &'a mut usize),
    /// As [`Act::Write`], for the image of a disk: whole blocks over what the file has already go to the card together, as
    /// many as lie in a row. That is a lot faster, and the power can cut it between two of them, as on any disk.
    WriteOver(&'a mut File, u64, &'a [u8], &'a mut usize),
    /// Makes zeros of so many bytes from a place on, for the image of a disk as [`Act::WriteOver`]. The file gets no longer.
    Clear(&'a mut File, u64, u64),
    /// Makes a file longer, up to a size. It does a part, so it is asked until that is the size. What the file gets reads as
    /// zeros.
    ///
    /// On exFAT only the room is taken, because there a file knows up to where it was written. The first write far behind
    /// that makes zeros of all that is before it. FAT knows no such thing, so the zeros are written here, 8 KB at a time:
    /// if not, the file would have what was deleted on the card before, and take it along wherever it goes.
    Lengthen(&'a mut File, u64),
    /// Cuts the end of a file off. It never makes one longer.
    Shorten(&'a mut File, u64),

    /// Starts to save a file under this name, new or in the place of the one that has it. Nothing but the four that follow
    /// may come before it is finished, and anything else gives it up.
    Save(&'a str),
    /// Adds bytes to the end. When this is stopped or fails, none of them were added, and it can be asked again.
    SaveBytes(&'a [u8]),
    /// Reads from another file on the way, to copy it or to change a part of it.
    SaveRead(&'a mut File, u64, &'a mut [u8], &'a mut usize),
    /// Makes a file of what there is until now, and goes on with it. From then on, only what comes after that goes when it is
    /// given up. It does nothing while the last cluster has room left.
    ///
    /// What is not kept is of no file yet. On a card that is pulled out, nobody ever gives it back, so whoever saves
    /// something large does this now and then, in a place where nobody takes the half of it for the whole.
    SaveKeep,
    /// The file is there.
    SaveFinish,
}

impl<B: Blocks> Volume<B> {
    pub const fn new(card: B) -> Self {
        Self {
            card,
            error: Error::Gone,
            blocks: [[0; BLOCK]; SLOTS],
            work: 0,
            changes: 0,
            cuts: 0,
            holds: 0,
            in_pieces: false,
            is_formatting: false,
            now: Stamp::EARLIEST,
            name: [0; 256],
            s: State::NOTHING,
        }
    }

    /// The card itself, for what is not about files. Whoever writes to it unmounts before, and mounts again after.
    pub fn card(&mut self) -> &mut B {
        &mut self.card
    }

    pub fn is_held(&self) -> bool {
        self.s.held != 0
    }

    /// The file that is held is everybody's again. Whoever held it gets [`Error::Changed`] from here on.
    pub fn let_go(&mut self) {
        (self.s.held, self.s.held_span) = (0, Span::NONE);
    }

    /// The date that files get from now on.
    pub fn set_now(&mut self, now: Stamp) {
        self.now = now;
    }

    /// Whether the acts from now on are short. One that takes long then does a part, gives [`Error::Unfinished`], and goes on
    /// from there when it is asked again. Others can use the card in between: that hurts neither, and until the last part
    /// nothing of it can be seen, except in an [`Act::Write`] far past the end of a file.
    ///
    /// Two hold the card for as long as they take: a file that is being saved, and [`Act::Unmount`]. To find a name takes as
    /// long as its folder is.
    pub fn in_pieces(&mut self, in_pieces: bool) {
        self.in_pieces = in_pieces;
    }

    /// Whether clusters are left to give back, as those of a large file that is deleted already. The next act that changes
    /// something does that first, so it is faster when somebody did it before with [`Act::Tidy`].
    pub fn has_more(&self) -> bool {
        self.s.n[FREEING].count > 0 || self.s.n[LOOSE].first != 0
    }

    pub fn system(&self) -> Option<System> {
        self.s.is_mounted.then_some(self.s.system)
    }

    /// How much there is of the file that is being saved.
    pub fn saved(&self) -> u64 {
        self.s.n[SAVING].size
    }

    /// The name that the last call left.
    pub fn name(&self, length: usize) -> Name<'_> {
        Name(self.name.get(..length).unwrap_or_default())
    }

    pub fn act(&mut self, act: Act<'_>) -> Result<(), Error> {
        // What the last one was about counts no more, also when it failed.
        (self.s.began, self.s.needed, self.s.barred) = (self.work, 0, Span::NONE);
        let error = match self.begin_and_do(act) {
            Some(()) => return Ok(()),
            None => self.error,
        };
        // When no card is mounted there is nothing to forget, and whoever makes one ready goes on with it.
        if error == Error::Gone && self.s.is_mounted {
            self.forget();
        }
        Err(error)
    }

    fn begin_and_do(&mut self, act: Act<'_>) -> Option<()> {
        match act {
            Act::Mount => {
                self.forget();
                let result = self.card.start();
                self.did(result)?;
                let mounted = self.mount();
                if mounted.is_none() && self.error != Error::Unfinished {
                    self.forget();
                }
                mounted
            }
            Act::Unmount => {
                self.in_pieces = false;
                let result = self.rest();
                if result.is_some() || self.error != Error::Unfinished {
                    self.forget();
                }
                result
            }
            Act::Rest => self.rest(),
            Act::Tidy => self.settle(),
            Act::StartFormat(label, serial, format) => self.start_format(label, serial, format),
            Act::GoOnFormatting(format) => self.go_on_formatting(format),
            Act::Stat(..)
            | Act::List(..)
            | Act::Label(..)
            | Act::Open(..)
            | Act::Hold(..)
            | Act::Read(..)
            | Act::Space(..) => {
                // A card that no longer takes a write is still good to read from.
                if self.finish_plan().is_none() && !matches!(self.error, Error::Damaged | Error::Corrupt) {
                    return None;
                }
                self.does(act)
            }
            Act::SaveBytes(..) | Act::SaveRead(..) => {
                self.mounted()?;
                self.does(act)
            }
            Act::SaveKeep | Act::SaveFinish => {
                self.mounted()?;
                // While the last cluster has room left, there is nothing to keep.
                let (size, cluster) = (self.s.n[SAVING].size, (BLOCK as u64) << self.s.shift);
                if matches!(act, Act::SaveKeep) && (size == 0 || size & (cluster - 1) != 0) {
                    return Some(());
                }
                self.does_and_settles(act)
            }
            _ => {
                self.begin()?;
                self.does_and_settles(act)
            }
        }
    }

    fn does_and_settles(&mut self, act: Act<'_>) -> Option<()> {
        let done = self.does(act);
        let error = self.error;
        if done.is_none() && error == Error::Gone {
            return None;
        }
        self.settle()?;
        self.error = error;
        done
    }

    pub(crate) fn mounted(&mut self) -> Option<()> {
        let error = if self.is_formatting { Error::InUse } else { Error::Gone };
        if self.s.is_mounted { Some(()) } else { self.no(error) }
    }

    pub(crate) fn forget(&mut self) {
        self.s = State::NOTHING;
        self.is_formatting = false;
        self.changes = self.changes.wrapping_add(1);
    }

    /// Starts a call that changes something.
    fn begin(&mut self) -> Option<()> {
        if self.s.is_mounted && self.card.is_locked() {
            return self.no(Error::Locked);
        }
        self.settle()?;
        if self.has_more() {
            return self.no(Error::Unfinished);
        }
        self.s.n[BEFORE] = Node::NONE;
        if self.s.note == 0 && self.make_note().is_none() {
            // A card that is full, or that has something else with that name, still has to let a person delete it.
            self.s.no_note = match self.error {
                Error::Exists => Error::NoLog,
                Error::Full | Error::FolderFull => self.error,
                _ => return None,
            };
            self.settle()?;
        }
        Some(())
    }

    fn rest(&mut self) -> Option<()> {
        self.settle()?;
        if !self.has_more() && self.s.spare != 0 {
            let first = core::mem::take(&mut self.s.spare);
            self.s.n[FREEING] = Node { first, count: 1, solid: true, ..Node::NONE };
            self.settle()?;
        }
        if self.has_more() {
            return self.no(Error::Unfinished);
        }
        let is_known = self.s.counted == self.s.clusters;
        if is_known && self.s.count_at != 0 && !self.s.is_count_right && !self.card.is_locked() {
            self.write_count(self.s.free)?;
            self.s.is_count_right = true;
        }
        Some(())
    }

    pub(crate) fn tell_space(&mut self, space: &mut Space) -> Option<()> {
        // A card that no longer takes a write has room all the same.
        if self.settle().is_none() && !matches!(self.error, Error::Damaged | Error::Corrupt) {
            return None;
        }
        if self.has_more() {
            return self.no(Error::Unfinished);
        }
        self.count_free()?;
        let free = self.s.free + u32::from(self.s.spare != 0);
        *space = Space { total: self.bytes_of(self.s.clusters), free: self.bytes_of(free) };
        Some(())
    }

    /// Finds the files of the card, which nobody knows yet.
    pub(crate) fn mount(&mut self) -> Option<()> {
        if !self.find_system(0)? {
            let first = *self.load(0)?;
            let is_signed = word(&first, 510) == 0xaa55;
            let mut number = 0;
            loop {
                if !is_signed || number == 4 {
                    return self.no(Error::Unknown);
                }
                let entry = &first[446 + 16 * number..][..16];
                let at = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]);
                if entry[4] != 0 && at > 0 && at < self.card.count() && self.find_system(at)? {
                    break;
                }
                number += 1;
            }
        }
        self.s.n[FOLDER] = self.s.n[ROOT];
        if self.is_exfat() {
            // The bitmap and the large letters are noted on the way.
            self.start(0);
            while self.next()? {}
            if self.s.bitmap == 0 {
                return self.no(Error::Corrupt);
            }
        }
        if self.s.count_at != 0 {
            self.read_count()?;
        }
        self.find_note()?;
        // From here on, to stop this is like stopping any other call.
        self.s.is_mounted = true;
        // A card that no longer takes a write is still good to read from.
        if self.settle().is_none() && self.error != Error::Damaged {
            return None;
        }
        Some(())
    }

    /// FAT32 keeps how many clusters are free.
    fn read_count(&mut self) -> Option<()> {
        let here = self.load(self.s.count_at)?;
        let (is_one, free, near) =
            (long(here, 0) == COUNT_MARKS.0 && long(here, 484) == COUNT_MARKS.1, long(here, 488), long(here, 492));
        if !is_one {
            self.s.count_at = 0;
            return Some(());
        }
        self.s.near = near;
        if free <= self.s.clusters {
            (self.s.is_count_shown, self.s.is_count_right) = (true, true);
            // A computer marks the card while it uses it. When it did not get to clean that up, the count is old.
            if long(self.load(self.s.table)?, 4) & 0x0c00_0000 == 0x0c00_0000 {
                (self.s.free, self.s.counted) = (free, self.s.clusters);
            }
        }
        Some(())
    }

    /// Whether a file system starts at a block. Then this is the one.
    fn find_system(&mut self, at: u32) -> Option<bool> {
        let count = self.card.count();
        let boot = self.load(at)?;
        if word(boot, 510) != 0xaa55 {
            return Some(false);
        }
        // All of it is counted in 64 bits here, so that no card makes one of them too large.
        let (system, shift, table, table_length, tables, root, heap, clusters, first, serial, count_at);
        if &boot[3..11] == b"EXFAT   " {
            // 512 bytes a block, one table, version 1. A table of more clusters than that would not fit on the card.
            if boot[108] != 9 || boot[109] > 16 || boot[110] != 1 || boot[105] != 1 || boot[95] >= 0x20 {
                return Some(false);
            }
            (system, shift) = (System::ExFat, u32::from(boot[109]));
            (table, table_length, tables) = (long(boot, 80).into(), long(boot, 84), 1);
            (root, heap) = (0, u64::from(long(boot, 88)));
            (clusters, first, serial, count_at) = (long(boot, 92), long(boot, 96), long(boot, 100), 0);
        } else {
            let (per_cluster, reserved, entries) = (u32::from(boot[13]), word(boot, 14), word(boot, 17));
            tables = u32::from(boot[16]);
            let or = |short: u32, long: u32| if short == 0 { long } else { short };
            let length = or(word(boot, 22), long(boot, 36));
            let total = or(word(boot, 19), long(boot, 32));
            root = u64::from(reserved) + u64::from(tables) * u64::from(length);
            heap = root + u64::from(entries / 16);
            shift = per_cluster.trailing_zeros();
            if !matches!(boot[0], 0xeb | 0xe9 | 0xe8)
                || word(boot, 11) != BLOCK as u32
                || !per_cluster.is_power_of_two()
                || reserved == 0
                || tables.wrapping_sub(1) > 1
                || entries % 16 != 0
                || length == 0
                || u64::from(total) < heap
            {
                return Some(false);
            }
            clusters = (total - heap as u32) >> shift;
            // By the specification the count alone decides, with these numbers. A small FAT32 breaks that rule, and
            // Linux opens it, so a root without a fixed place decides first.
            system = match clusters {
                0 => return Some(false),
                1..0x0fff_fff6 if entries == 0 => System::Fat32,
                1..4085 => System::Fat12,
                4085..65525 => System::Fat16,
                _ => return Some(false),
            };
            let is_32 = system == System::Fat32;
            // FAT32 can say that only one of the tables is kept.
            let is_one = is_32 && boot[40] & 0x80 != 0;
            let only = if is_one { u32::from(boot[40] & 0xf) } else { 0 };
            if only >= tables {
                return Some(false);
            }
            table = u64::from(reserved) + u64::from(only) * u64::from(length);
            table_length = length;
            first = if is_32 { long(boot, 44) } else { 1 };
            serial = if is_32 { long(boot, 67) } else { long(boot, 39) };
            let at_count = word(boot, 48);
            count_at = if is_32 && at_count < reserved { at_count } else { 0 };
            self.s.n[ROOT].count = if is_32 { ALL } else { entries / 16 };
            self.s.tables = if is_one { 1 } else { tables };
        }
        let s = &mut self.s;
        if system == System::ExFat {
            (s.n[ROOT].count, s.tables) = (ALL, 1);
        }
        (s.width, s.mask) = match system {
            System::Fat12 => (3, 0xfff),
            System::Fat16 => (4, 0xffff),
            System::Fat32 => (8, 0x0fff_ffff),
            System::ExFat => (8, u32::MAX),
        };
        // The table has to have a place for each cluster, and to end before the first one. Clusters past the end of the
        // card, as after a copy to a smaller one, are not counted, so nobody ever asks for them.
        let needed = ((u64::from(clusters) + 2) * u64::from(s.width)).div_ceil(2 * BLOCK as u64);
        let start = u64::from(at);
        let after = (start + heap).min(count.into()) as u32;
        s.clusters = clusters.min((count - after) >> shift);
        (s.shift, s.table, s.table_length) = (shift, (start + table) as u32, table_length);
        (s.heap, s.fixed_root) = (after, (start + root) as u32);
        (s.serial, s.count_at) = (serial, if count_at == 0 { 0 } else { at + count_at });
        s.n[ROOT].first = first;
        let is_whole = s.clusters > 0
            && u64::from(table_length) >= needed
            && table + u64::from(tables) * u64::from(table_length) <= heap
            && (first == 1 || self.has(first));
        (self.s.system, self.s.is_exfat) = (system, system == System::ExFat);
        Some(is_whole)
    }

    /// The bitmap and the large letters of exFAT, which are files without a name in the root.
    pub(crate) fn note_table(&mut self, entry: &Raw) -> Option<()> {
        let (first, length) = (long(entry, 20), wide(entry, 24));
        let count = self.clusters_for(length.min(u32::MAX.into()));
        let is_bitmap = entry[0] == BITMAP;
        let is_whole = self.has(first) && (!is_bitmap || length >= self.s.clusters.div_ceil(8).into());
        if is_bitmap && (entry[1] & 1 != 0 || self.s.bitmap != 0) || !is_bitmap && !is_whole {
            return Some(());
        }
        // Once the bitmap is known, nobody comes here for it again, so at this time there is no file.
        self.s.n[if is_bitmap { FILE } else { CASES }] = Node { first, count, ..Node::NONE };
        if !is_bitmap {
            self.s.letters_length = (length as u32).min(0x2_0000);
            return Some(());
        }
        // Everyone writes it in a row, and reading it is a lot faster when that is so.
        for number in 0..if is_whole { count } else { 1 } {
            if !is_whole || !self.seek(FILE, number)? || self.s.n[FILE].cluster != first + number {
                return self.no(Error::Corrupt);
            }
        }
        self.s.bitmap = self.block_of(first);
        Some(())
    }

    /// How many clusters so many bytes need, which are no more than the card can have.
    #[inline(never)]
    pub(crate) fn clusters_for(&self, bytes: u64) -> u32 {
        let shift = 9 + self.s.shift;
        ((bytes + (1 << shift) - 1) >> shift) as u32
    }

    #[inline(never)]
    pub(crate) fn bytes_of(&self, clusters: u32) -> u64 {
        u64::from(clusters) << (9 + self.s.shift)
    }

    pub(crate) fn info(&self) -> Info {
        let attributes = self.attributes();
        let is_folder = self.is_folder();
        let (size, _) = self.sizes();
        Info {
            is_folder,
            is_read_only: attributes & READ_ONLY != 0,
            is_hidden: attributes & HIDDEN != 0,
            size: if is_folder { 0 } else { size },
            modified: Stamp::unpacked(if self.is_exfat() { long(&self.s.e[0], 12) } else { long(&self.s.e[0], 22) }),
        }
    }

    pub(crate) fn list_folder(&mut self, path: &str, place: &mut Option<Place>, each: Each<'_>) -> Option<()> {
        self.enter_folder(path)?;
        self.s.is_wanted = false;
        self.start(place.take().unwrap_or_default().0);
        while self.next()? {
            let here = Place(self.s.first_index);
            if each(Entry { name: self.name(self.s.letters_found), info: self.info(), place: here }).is_break() {
                *place = Some(here);
                break;
            }
        }
        Some(())
    }
}

pub(crate) const COUNT_MARKS: (u32, u32) = (0x4161_5252, 0x6141_7272);
