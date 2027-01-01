// SPDX-License-Identifier: GPL-3.0-only

//! Writes down what the person allowed. Reading it is in `grants.rs`.

use oxiflipper_ports::{Files, mods::ModName};
use oxiflipper_storage::Error;

use super::{
    OWN,
    grants::{FILE, Grant, Grants, HEAD, HOME, HomeName, MARK, MOST, NAME, Old, SEAL, digest_of, is_same},
    path,
    tally::Book,
};
use crate::package::Allowed;

impl Grant {
    pub fn new(id: &str, folder: HomeName, name: ModName, allowed: Allowed) -> Self {
        Self { id: digest_of(id), folder, name, allowed, is_deleted: false }
    }

    fn to_bytes(&self) -> [u8; Self::LENGTH] {
        let Self { id, folder, name, allowed, is_deleted } = self;
        let mut bytes = [0; Self::LENGTH];
        let mut left = &mut bytes[..];
        let mut put = |part: &[u8], room: usize| {
            let (to, rest) = core::mem::take(&mut left).split_at_mut(room);
            to[..part.len()].copy_from_slice(part);
            left = rest;
        };
        put(id, id.len());
        for (text, room) in [(folder.as_str(), HOME), (name.as_str(), NAME)] {
            put(&[text.len() as u8], 1);
            put(text.as_bytes(), room);
        }
        put(&[u8::from(*is_deleted)], 1);
        put(&allowed.to_bytes(), Allowed::LENGTH);
        bytes
    }
}

impl Grants<'_> {
    /// This is what the person said about the mod with this folder, whatever they said of it before.
    pub async fn keep(&self, files: &mut Files<'_>, grant: &Grant) -> Result<(), Error> {
        self.put(files, grant.folder.as_str(), Some(grant)).await
    }

    /// There is nothing left of the mod, so its folder is nobody's.
    pub async fn forget(&self, files: &mut Files<'_>, folder: &HomeName) -> Result<(), Error> {
        self.put(files, folder.as_str(), None).await
    }

    /// Writes all of it again, with this in the place of what there was for the folder. The file from before stays until the new
    /// one is whole.
    async fn put(&self, files: &mut Files<'_>, folder: &str, new: Option<&Grant>) -> Result<(), Error> {
        let mut has_it = false;
        let old = self.each(files, &mut |grant| has_it |= is_same(grant.folder.as_str(), folder)).await?;
        has_it &= old.is_some();
        let before = old.as_ref().map_or(0, |old| old.count);
        let count = before + u32::from(new.is_some() && !has_it) - u32::from(new.is_none() && has_it);
        if count > MOST {
            return Err(Error::Full);
        }
        match files.make_folder(path(OWN)?).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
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
        let mut saving = files.save(path(FILE)?).await?;
        saving.write(&head).await?;
        let is_new = old.is_none();
        if let Some(Old { mut file, book: old, .. }) = old {
            // Somebody else could have written to it since it was looked at, so what is copied has to have the seal too.
            let mut copied = self.begin();
            copied.update(&write_head(before, old));
            for at in 0..before {
                let mut bytes = [0; Grant::LENGTH];
                let place = HEAD as u64 + u64::from(at) * Grant::LENGTH as u64;
                if saving.read(&mut file, place, &mut bytes).await? < bytes.len() {
                    return Err(Error::Changed);
                }
                copied.update(&bytes);
                if Grant::from_bytes(&bytes).is_some_and(|grant| is_same(grant.folder.as_str(), folder)) {
                    let Some(new) = new else { continue };
                    bytes = new.to_bytes();
                }
                hash.update(&bytes);
                saving.write(&bytes).await?;
            }
            let mut seal = [0; SEAL];
            saving.read(&mut file, HEAD as u64 + u64::from(before) * Grant::LENGTH as u64, &mut seal).await?;
            if seal != self.seal(copied) {
                return Err(Error::Changed);
            }
        }
        if let Some(new) = new.filter(|_| !has_it) {
            hash.update(&new.to_bytes());
            saving.write(&new.to_bytes()).await?;
        }
        saving.write(&self.seal(hash)).await?;
        saving.finish().await?;
        // The file is there first. With the power gone in between it is still a right one.
        if is_new { Ok(()) } else { self.tally.keep(book) }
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
