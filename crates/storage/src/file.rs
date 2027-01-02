// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Act, Error, Volume,
    blocks::{BLOCK, Blocks},
    folder::{ARCHIVE, FOLDER, READ_ONLY},
    table::{BEFORE, Cell, END, FILE, FREEING, LOOSE, Node, SAVING},
};

const BLOCK_SIZE: u64 = BLOCK as u64;
/// How many bytes become zeros in one piece: 8 KB.
const ZEROS: u64 = 16 * BLOCK_SIZE;
/// How many clusters a file gets at once while it is made longer: on exFAT it only takes them, and on FAT they are for the
/// next zeros.
const ROOM: u32 = 64;
const ROOM_EXFAT: u32 = 1024;

/// A file that was opened. It is only a note of where the file is, so there is nothing to close, and dropping it
/// loses nothing. It stays with the name, and is [`Error::Changed`] once the file is renamed or deleted.
#[derive(Clone)]
pub struct File {
    node: Node,
    /// The sum of what tells it from another one that later has its entries.
    mark: u32,
    serial: u32,
    /// When it was last compared with the card.
    changes: u32,
    /// The clusters are where they were as long as nobody cut a file since.
    cuts: u32,
    /// Whoever has it holds the file.
    hold: u32,
    is_read_only: bool,
}

impl File {
    pub const NONE: Self =
        Self { node: Node::NONE, mark: 0, serial: 0, changes: 0, cuts: 0, hold: 0, is_read_only: false };

    /// In bytes, as of the last call that used it.
    pub fn size(&self) -> u64 {
        self.node.size
    }

    /// It says that it is only for reading.
    pub fn is_read_only(&self) -> bool {
        self.is_read_only
    }
}

enum Way<'a> {
    Read(&'a mut [u8]),
    /// Over what is there already.
    Over(&'a [u8]),
    /// Where nothing is yet. What is after them in their last block is lost.
    New(&'a [u8]),
    Zeros(u64),
    /// Over what is there already too.
    Clear(u64),
}

/// The smaller of a length in memory and one on the card.
fn least(one: usize, other: u64) -> usize {
    if other < one as u64 { other as usize } else { one }
}

impl<B: Blocks> Volume<B> {
    pub(crate) fn does(&mut self, act: Act<'_>) -> Option<()> {
        let is_disk = matches!(act, Act::WriteOver(..));
        match act {
            Act::Mount | Act::Unmount | Act::Rest | Act::Tidy | Act::StartFormat(..) | Act::GoOnFormatting(..) => {
                Some(())
            }
            Act::Stat(path, info) => self.describe(path, info),
            Act::List(path, place, each) => self.list_folder(path, place, each),
            Act::Space(space) => self.tell_space(space),
            Act::Label(length) => {
                *length = self.read_label()?;
                Some(())
            }
            Act::Open(path, file) => self.open_file(path, file),
            Act::Hold(path, file) => {
                if self.s.held != 0 {
                    return self.no(Error::InUse);
                }
                self.open_file(path, file)?;
                self.holds = self.holds.wrapping_add(1).max(1);
                (self.s.held, self.s.held_span, file.hold) = (self.holds, file.node.span, self.holds);
                Some(())
            }
            Act::Read(file, at, into, count) | Act::SaveRead(file, at, into, count) => {
                self.refresh(file, false)?;
                let done = self.read_file(at, into);
                self.put_back(file, done.is_some());
                *count = done?;
                Some(())
            }
            Act::MakeFolder(path) => self.make(path, FOLDER),
            Act::Delete(path) => self.delete_entry(path),
            Act::Rename(from, to) => self.rename_entry(from, to, false),
            Act::Replace(from, to) => self.rename_entry(from, to, true),
            Act::SetLabel(label) => self.set_label(label),
            Act::Create(path) => self.create_file(path),
            Act::Write(file, at, bytes, count) | Act::WriteOver(file, at, bytes, count) => {
                self.refresh(file, true)?;
                let done = self.write_file(at, bytes, is_disk);
                self.put_back(file, done.is_some());
                *count = done?;
                Some(())
            }
            Act::Clear(file, at, count) => {
                self.refresh(file, true)?;
                // What was never written reads as zeros already.
                let count = count.min(self.s.n[FILE].valid.saturating_sub(at));
                let done = self.transfer(Way::Clear(count), FILE, at);
                self.put_back(file, done.is_some());
                done
            }
            Act::Lengthen(file, size) => {
                self.refresh(file, true)?;
                let done = self.lengthen(size);
                self.put_back(file, done.is_some());
                done
            }
            Act::Shorten(file, size) => {
                self.refresh(file, true)?;
                let done = self.shorten(size);
                self.put_back(file, done.is_some());
                done
            }
            Act::Save(path) => self.save(path),
            Act::SaveBytes(bytes) => self.save_bytes(bytes),
            Act::SaveKeep | Act::SaveFinish => self.place_save(),
        }
    }

    fn open_file(&mut self, path: &str, file: &mut File) -> Option<()> {
        self.find_path(path, Error::IsAFolder)?;
        if self.is_folder() {
            return self.no(Error::IsAFolder);
        }
        self.check_free()?;
        *file = File { mark: self.mark()?, serial: self.s.serial, ..File::NONE };
        self.bring(file)
    }

    /// Makes a file the one that the call is about. It has to be still what it was when it was opened.
    fn refresh(&mut self, file: &mut File, to_change: bool) -> Option<()> {
        if file.serial != self.s.serial || file.hold != 0 && file.hold != self.s.held {
            return self.no(Error::Changed);
        }
        if file.hold == 0 && file.node.span == self.s.held_span {
            return self.no(Error::InUse);
        }
        if file.changes == self.changes {
            self.s.n[FILE] = file.node;
        } else {
            self.s.span = file.node.span;
            if !self.read_set()? || self.mark()? != file.mark || self.is_folder() {
                return self.no(Error::Changed);
            }
            self.bring(file)?;
        }
        if to_change && file.is_read_only { self.no(Error::Protected) } else { Some(()) }
    }

    /// Takes what the entries say that were read last.
    fn bring(&mut self, file: &mut File) -> Option<()> {
        self.take_up(FILE)?;
        let it = &mut self.s.n[FILE];
        if it.first == file.node.first && file.cuts == self.cuts {
            (it.number, it.cluster) = (file.node.number, file.node.cluster);
        }
        file.is_read_only = self.attributes() & READ_ONLY != 0;
        self.put_back(file, true);
        Some(())
    }

    /// Gives the file to its owner again. Of one that did not change there is only the place where the call got to.
    fn put_back(&mut self, file: &mut File, is_done: bool) {
        let it = self.s.n[FILE];
        if is_done {
            file.node = it;
            (file.changes, file.cuts) = (self.changes, self.cuts);
        } else if it.first == file.node.first {
            (file.node.number, file.node.cluster) = (it.number, it.cluster);
        }
    }

    /// FAT keeps the size in 32 bits.
    fn check_size(&mut self, size: u64) -> Option<()> {
        let most = if self.is_exfat() { self.bytes_of(self.s.clusters) } else { u32::MAX.into() };
        if size > most { self.no(Error::TooLarge) } else { Some(()) }
    }

    /// Takes bytes from the clusters of a file or puts them there. Whole blocks in a row go together.
    fn transfer(&mut self, mut way: Way<'_>, node: usize, from: u64) -> Option<()> {
        let length = match &way {
            Way::Read(into) => into.len() as u64,
            Way::Over(bytes) | Way::New(bytes) => bytes.len() as u64,
            Way::Zeros(count) | Way::Clear(count) => *count,
        };
        let grows = matches!(way, Way::New(_) | Way::Zeros(_));
        let mut done = 0;
        while done < length {
            let (at, left) = (from + done, length - done);
            let (number, place) = ((at / BLOCK_SIZE) as u32, at as usize % BLOCK);
            let block = self.block(node, number, grows)?;
            if block == 0 {
                return self.no(Error::Corrupt);
            }
            let start = done as usize;
            let count;
            if place == 0 && left >= BLOCK_SIZE {
                let most = (left / BLOCK_SIZE) as u32;
                let mut blocks = 1;
                while blocks < most && self.block(node, number + blocks, grows)? == block + blocks {
                    blocks += 1;
                }
                count = blocks as usize * BLOCK;
                self.drop_blocks(block, blocks);
                let result = match &mut way {
                    Way::Read(into) => self.card.read(block, into[start..][..count].as_chunks_mut().0),
                    Way::Over(bytes) | Way::New(bytes) => self.card.write(block, bytes[start..][..count].as_chunks().0),
                    Way::Zeros(_) | Way::Clear(_) => self.card.zero(block, blocks),
                };
                self.did(result)?;
            } else {
                count = least(BLOCK - place, left);
                let here = if grows && place == 0 {
                    self.blank(block)?
                } else if let Way::Read(_) = way {
                    self.load(block)?
                } else {
                    self.change(block)?
                };
                let here = &mut here[place..][..count];
                match &mut way {
                    Way::Read(into) => into[start..][..count].copy_from_slice(here),
                    Way::Over(bytes) | Way::New(bytes) => here.copy_from_slice(&bytes[start..][..count]),
                    Way::Zeros(_) | Way::Clear(_) => here.fill(0),
                }
            }
            done += count as u64;
        }
        Some(())
    }

    /// Reads from a place of the file. Gives how much there was, which is less than the room only at its end.
    fn read_file(&mut self, at: u64, into: &mut [u8]) -> Option<usize> {
        let length = least(into.len(), self.s.n[FILE].size.saturating_sub(at));
        // What was never written has whatever was on the card before, which is not of this file.
        let known = least(length, self.s.n[FILE].valid.saturating_sub(at));
        let (into, rest) = into[..length].split_at_mut(known);
        rest.fill(0);
        self.transfer(Way::Read(into), FILE, at)?;
        Some(length)
    }

    /// Writes to a place of the file, and gives how much of it that was.
    ///
    /// All that comes after what the file has goes in one call, whole or not at all, and a gap before it becomes zeros.
    /// Over what the file has already, a call ends with the block, because that is what the card can change as one. For the
    /// image of a disk, whole blocks go together there too, and the power can cut it between two of them.
    fn write_file(&mut self, at: u64, bytes: &[u8], is_disk: bool) -> Option<usize> {
        let valid = self.s.n[FILE].valid;
        if bytes.is_empty() {
            return Some(0);
        }
        if at < valid {
            let place = at as usize % BLOCK;
            let mut count = least(bytes.len(), valid - at);
            if is_disk && place == 0 && count >= BLOCK {
                count -= count % BLOCK;
            } else {
                count = count.min(BLOCK - place);
            }
            self.transfer(Way::Over(&bytes[..count]), FILE, at)?;
            return Some(count);
        }
        self.check_size(at)?;
        if B::IS_SHARED && self.in_pieces && at - valid > ZEROS {
            self.add((valid | (ZEROS - 1)) + 1, &[], 0)?;
            return self.no(Error::Unfinished);
        }
        self.add(at, bytes, 0)?;
        Some(bytes.len())
    }

    /// Puts bytes at a place where the file has none yet, and zeros before them. It also takes clusters for up to the size
    /// of `room`, if there are so many.
    fn add(&mut self, at: u64, bytes: &[u8], room: u64) -> Option<()> {
        let end = at + bytes.len() as u64;
        self.check_size(end)?;
        let valid = self.s.n[FILE].valid;
        self.transfer(Way::Zeros(at - valid), FILE, valid)?;
        self.transfer(Way::New(bytes), FILE, at)?;
        if room > end && self.block(FILE, ((room - 1) / BLOCK_SIZE) as u32, true).is_none() && self.error != Error::Full
        {
            return None;
        }
        self.place(end.max(self.s.n[FILE].size), end)
    }

    /// Decides what the file has from now on.
    fn place(&mut self, size: u64, valid: u64) -> Option<()> {
        self.attach(FILE)?;
        (self.s.n[FILE].size, self.s.n[FILE].valid) = (size, valid);
        self.plan_place(FILE)?;
        let Node { first, cluster, solid, .. } = self.s.n[FILE];
        if self.s.n[BEFORE].count > 0 && first != 0 && !solid {
            // The size comes first: a file with more clusters than it needs is one that every system can read.
            self.cell(cluster, Cell::Plan, END)?;
        }
        self.decide()
    }

    /// Makes the file longer, up to a size. What it gets reads as zeros. On exFAT only the room is taken, because there a
    /// file knows up to where it was written. FAT knows no such thing, so the zeros are written here, 8 KB in a call.
    fn lengthen(&mut self, size: u64) -> Option<()> {
        let Node { first, size: now, valid, .. } = self.s.n[FILE];
        if size <= now {
            return Some(());
        }
        self.check_size(size)?;
        let (wanted, has) = (self.clusters_for(size), self.clusters_for(now));
        if first == 0 && self.s.counted == self.s.clusters && self.s.free < wanted {
            return self.no(Error::Full);
        }
        if !self.is_exfat() {
            let end = size.min((now | (ZEROS - 1)) + 1);
            return self.add(end, &[], size.min(now + self.bytes_of(ROOM)));
        }
        if has < wanted {
            self.seek(FILE, END)?;
            let most = ROOM_EXFAT.min(wanted - has);
            while self.s.n[LOOSE].count < most && !self.is_enough(self.s.began) {
                // Only those in a row, so that their links stay out of the table.
                let next = self.s.n[LOOSE].cluster + 1;
                if self.s.n[LOOSE].count > 0 && !(self.has(next) && self.is_free(next)?) {
                    break;
                }
                self.take(self.s.n[FILE].cluster)?;
            }
        }
        self.place(size.min(self.bytes_of(has + self.s.n[LOOSE].count)), valid)
    }

    /// Cuts the end of the file off.
    fn shorten(&mut self, size: u64) -> Option<()> {
        let Node { size: now, valid, .. } = self.s.n[FILE];
        if size >= now {
            return Some(());
        }
        let keeps = self.clusters_for(size);
        if keeps > 0 {
            self.cut(FILE, keeps, BEFORE)?;
        } else {
            self.hand(FILE, BEFORE);
            self.s.n[FILE] = Node { span: self.s.n[FILE].span, ..Node::NONE };
        }
        self.place(size, valid.min(size))
    }

    fn save(&mut self, path: &str) -> Option<()> {
        self.enter_new(path, Error::IsAFolder)?;
        self.s.is_new = !self.make_room()?;
        let mut span = self.s.room;
        if !self.s.is_new {
            if self.is_folder() {
                return self.no(Error::IsAFolder);
            }
            self.check_open()?;
            self.check_free()?;
            let _ = self.take_up(BEFORE);
            span = self.s.span;
        }
        self.s.n[SAVING] = Node { span, ..Node::NONE };
        Some(())
    }

    /// Adds bytes to the end of what is being saved. When this is stopped or fails, none of them were added.
    fn save_bytes(&mut self, bytes: &[u8]) -> Option<()> {
        let before = self.s.n[SAVING].size;
        let size = before + bytes.len() as u64;
        self.check_size(size)?;
        self.transfer(Way::New(bytes), SAVING, before)?;
        (self.s.n[SAVING].size, self.s.n[SAVING].valid) = (size, size);
        Some(())
    }

    /// Decides that the file that is being saved has all that there is of it.
    fn place_save(&mut self) -> Option<()> {
        // A write that was stopped can leave more than there is use for.
        let keeps = self.clusters_for(self.s.n[SAVING].size) - self.s.n[SAVING].count;
        if keeps < self.s.n[LOOSE].count {
            if keeps == 0 {
                self.s.n[FREEING] = self.s.n[LOOSE];
                self.s.n[LOOSE] = Node::NONE;
            } else {
                self.cut(LOOSE, keeps, FREEING)?;
                if self.s.n[FREEING].count > 0 && !self.s.n[LOOSE].solid {
                    self.cell(self.s.n[LOOSE].cluster, Cell::Write, END)?;
                }
            }
            self.free_all()?;
        }
        self.s.n[FILE] = self.s.n[SAVING];
        self.attach(FILE)?;
        if self.s.is_new {
            self.new_head(ARCHIVE);
            self.plan_new()?;
        } else {
            self.plan_place(FILE)?;
        }
        self.decide()?;
        self.s.n[SAVING] = self.s.n[FILE];
        (self.s.n[BEFORE], self.s.is_new) = (Node::NONE, false);
        Some(())
    }
}
