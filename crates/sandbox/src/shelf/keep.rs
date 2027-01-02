// SPDX-License-Identifier: GPL-3.0-only

//! Writes down what the person allowed. Reading it is in `grants.rs`.

use oxiflipper_ports::{Missed, PlainFiles, but};
use oxiflipper_storage::Error;

use super::{
    OWN,
    grants::{FILE, Grant, Grants, HEAD, MARK, MOST, Old, SEAL, is_same},
    path,
    tally::Book,
};

impl Grants<'_> {
    /// This is what the person said about the mod with this folder, whatever they said of it before.
    pub fn keep(&self, files: PlainFiles<'_>, grant: &Grant) -> Result<(), Missed> {
        self.put(files, grant.folder(), Some(grant))
    }

    /// There is nothing left of the mod, so its folder is nobody's.
    pub fn forget(&self, files: PlainFiles<'_>, folder: &str) -> Result<(), Missed> {
        self.put(files, folder, None)
    }

    /// Writes all of it again, with this in the place of what there was for the folder. The file from before stays until the new
    /// one is whole.
    fn put(&self, files: PlainFiles<'_>, folder: &str, new: Option<&Grant>) -> Result<(), Missed> {
        let mut has_it = false;
        let old = self.each(files, &mut |grant| has_it |= is_same(grant.folder(), folder))?;
        has_it &= old.is_some();
        let before = old.as_ref().map_or(0, |old| old.count);
        let count = before + u32::from(new.is_some() && !has_it) - u32::from(new.is_none() && has_it);
        if count > MOST {
            return Err(Error::Full.into());
        }
        files.make_folder(path(OWN)?).or_else(but(Error::Exists))?;
        let books = self.tally.books();
        let book = match &old {
            Some(Old { book, .. }) => Book { written: book.written.checked_add(1).ok_or(Error::Full)?, ..*book },
            None => {
                let last = books.iter().map(|book| book.number).max().unwrap_or(0);
                let book = Book { number: last.checked_add(1).ok_or(Error::Full)?, written: 1 };
                self.tally.keep(book)?;
                book
            }
        };
        let mut hash = self.begin();
        let head = write_head(count, book);
        hash.update(&head);
        let (is_new, mut old) = (old.is_none(), old);
        files.save(path(FILE)?, &mut |saving| {
            saving.write(&head)?;
            if let Some(Old { file, book: old, .. }) = &mut old {
                // Somebody else could have written to it since it was looked at, so what is copied has to have the seal too.
                let mut copied = self.begin();
                copied.update(&write_head(before, *old));
                let mut grant = Grant::EMPTY;
                for at in 0..before {
                    let place = HEAD as u64 + u64::from(at) * Grant::LENGTH as u64;
                    if files.read(file, place, grant.room())? < Grant::LENGTH {
                        return Err(Error::Changed.into());
                    }
                    copied.update(grant.bytes());
                    let is_it = grant.is_right() && is_same(grant.folder(), folder);
                    let Some(stays) = (if is_it { new } else { Some(&grant) }) else { continue };
                    hash.update(stays.bytes());
                    saving.write(stays.bytes())?;
                }
                let mut seal = [0; SEAL];
                files.read(file, HEAD as u64 + u64::from(before) * Grant::LENGTH as u64, &mut seal)?;
                if seal != self.seal(copied) {
                    return Err(Error::Changed.into());
                }
            }
            if let Some(new) = new.filter(|_| !has_it) {
                hash.update(new.bytes());
                saving.write(new.bytes())?;
            }
            saving.write(&self.seal(hash.clone()))
        })?;
        // The file is there first. With the power gone in between it is still a right one.
        if !is_new {
            self.tally.keep(book)?;
        }
        Ok(())
    }
}

fn write_head(count: u32, book: Book) -> [u8; HEAD] {
    let mut head = [0; HEAD];
    head[..8].copy_from_slice(&MARK);
    for (place, number) in head[8..].as_chunks_mut().0.iter_mut().zip([count, book.number, book.written]) {
        *place = number.to_le_bytes();
    }
    head
}
