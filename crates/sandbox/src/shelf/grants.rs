// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_hash::{Sha256, sha256};
use oxiflipper_ports::Files;
use oxiflipper_storage::{Error, File};

use super::{
    OWN, path,
    vault::{Book, Vault},
};
use crate::package::Allowed;

const FILE: &str = "/ext/.mods/allowed";
const MARK: [u8; 8] = *b"OXIYES\0\x02";
/// The mark, how many there are, and the [`Book`].
const HEAD: usize = 20;
const SEAL: usize = 32;
/// No card has as many. It is so that nobody makes the device read for minutes.
const MOST: u32 = 2048;

/// The folder of a mod in `apps_data`, as it is named there.
pub(super) type HomeName = Text<48>;

type Digest = [u8; 16];

/// What the person allowed for one mod, and which folder is its own.
///
/// The folder belongs to the mod that was allowed with it first, and stays its own as long as this is there. Another one
/// that names the same folder gets one with a number behind the name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Grant {
    id: Digest,
    folder: Digest,
    /// None after the mod was deleted and its files were not.
    allowed: Option<Allowed>,
}

/// All that the person allowed, in a file on the card with the mods. A mod with the right to change files and a program
/// both get at the card, so the file has a seal that only this device can make. One without the right seal is as if there
/// was none, and the person is asked again. So they are on another device too, which has another secret.
///
/// An older file of the same device has the right seal too. So the device keeps how often it wrote the one on this card,
/// and one that was written less often is as if there was none: what the person took back stays taken back.
pub(super) struct Grants<'a> {
    vault: Vault<'a>,
}

/// What is known of one mod.
#[derive(Clone, Default)]
pub(super) struct Known {
    pub allowed: Option<Allowed>,
    /// The folder that it has, or that it would get. None is that its package names one that no folder can be.
    pub folder: Option<HomeName>,
}

impl Grant {
    const LENGTH: usize = 16 + 16 + Allowed::LENGTH;

    fn to_bytes(self) -> [u8; Self::LENGTH] {
        let mut bytes = [0; Self::LENGTH];
        bytes[..16].copy_from_slice(&self.id);
        bytes[16..32].copy_from_slice(&self.folder);
        // No file has a hash of zeros.
        bytes[32..].copy_from_slice(&self.allowed.map_or([0; Allowed::LENGTH], Allowed::to_bytes));
        bytes
    }

    fn from_bytes(bytes: &[u8; Self::LENGTH]) -> Self {
        let (id, folder) = (part(&bytes[..16]), part(&bytes[16..32]));
        let allowed = bytes.last_chunk::<{ Allowed::LENGTH }>().filter(|bytes| **bytes != [0; _]);
        Self { id, folder, allowed: allowed.and_then(Allowed::from_bytes) }
    }
}

fn part(bytes: &[u8]) -> Digest {
    let mut digest = Digest::default();
    digest.iter_mut().zip(bytes).for_each(|(to, byte)| *to = *byte);
    digest
}

fn digest_of(text: &str) -> Digest {
    part(&sha256(&[text.as_bytes()]))
}

/// Whatever the capitals, because the card finds the folder with any.
fn digest_of_folder(name: &str) -> Digest {
    let mut hash = Sha256::new();
    for letter in name.chars().flat_map(char::to_lowercase) {
        hash.update(letter.encode_utf8(&mut [0; 4]).as_bytes());
    }
    part(&hash.finish())
}

/// What a mod whose package names this folder can get, the one that it wants first.
fn folders(wanted: &str) -> impl Iterator<Item = HomeName> {
    let is_name = !wanted.is_empty() && !wanted.contains(['/', '\\']) && !wanted.starts_with('.');
    let first = Text::whole(wanted).filter(|_| is_name && wanted.len() <= 40);
    let others = (2..100).map(move |number| Text::from_format(format_args!("{wanted}-{number}")));
    let has_first = first.is_some();
    first.into_iter().chain(others.take_while(move |_| has_first))
}

impl<'a> Grants<'a> {
    pub const fn new(vault: Vault<'a>) -> Self {
        Self { vault }
    }

    /// HMAC-SHA-256, over what `inner` began with.
    fn seal(&self, inner: Sha256) -> [u8; SEAL] {
        sha256(&[&self.pad(0x5C), &inner.finish()])
    }

    fn begin(&self) -> Sha256 {
        let mut inner = Sha256::new();
        inner.update(&self.pad(0x36));
        inner
    }

    fn pad(&self, with: u8) -> [u8; 64] {
        let mut pad = [with; 64];
        pad.iter_mut().zip(self.vault.secret()).for_each(|(to, byte)| *to ^= byte);
        pad
    }

    /// Gives each of them, and only then says whether the seal is right and the file the last one. With no file there are
    /// none.
    async fn each(&self, files: &mut Files<'_>, mut each: impl FnMut(&Grant)) -> Result<Option<Old>, Error> {
        let mut file = match files.open(path(FILE)?).await {
            Ok(file) => file,
            Err(Error::NotFound) => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut head = [0; HEAD];
        if files.read(&mut file, 0, &mut head).await? < head.len() {
            return Ok(None);
        }
        let Some((count, book)) = read_head(&head).filter(|(count, _)| *count <= MOST) else { return Ok(None) };
        // One that was written more often is from when the power went before the device could keep that.
        let is_last = self.vault.books().iter().any(|kept| kept.number == book.number && kept.written <= book.written);
        if !is_last || book.number == 0 {
            return Ok(None);
        }
        let mut hash = self.begin();
        hash.update(&head);
        let mut bytes = [0; 4 * Grant::LENGTH];
        let mut at = HEAD as u64;
        let mut left = count as usize * Grant::LENGTH;
        while left > 0 {
            let part = &mut bytes[..left.min(4 * Grant::LENGTH)];
            if files.read(&mut file, at, part).await? < part.len() {
                return Ok(None);
            }
            hash.update(part);
            part.as_chunks().0.iter().for_each(|bytes| each(&Grant::from_bytes(bytes)));
            at += part.len() as u64;
            left -= part.len();
        }
        let mut seal = [0; SEAL];
        let is_whole = files.read(&mut file, at, &mut seal).await? == SEAL;
        Ok((is_whole && seal == self.seal(hash)).then_some(Old { file, count, book }))
    }

    /// What the person said about this mod, whose package names this folder.
    pub async fn find(&self, files: &mut Files<'_>, id: &str, folder: &str) -> Result<Known, Error> {
        let id = digest_of(id);
        let mut found = None;
        let is_right = self.each(files, |grant| {
            if grant.id == id {
                found = Some(*grant);
            }
        });
        let found = if is_right.await?.is_some() { found } else { None };
        if let Some(name) = found.and_then(|grant| folders(folder).find(|name| digest(name) == grant.folder)) {
            return Ok(Known { allowed: found.and_then(|grant| grant.allowed), folder: Some(name) });
        }
        // It is new, or this version of it wants another folder. That is another question.
        for name in folders(folder) {
            let wanted = digest(&name);
            let mut is_taken = false;
            let takes = |grant: &Grant| is_taken |= grant.folder == wanted && grant.id != id;
            let is_right = self.each(files, takes).await?.is_some();
            if !is_taken || !is_right {
                return Ok(Known { allowed: None, folder: Some(name) });
            }
        }
        Ok(Known::default())
    }

    /// The person allowed this file, with these rights and this folder.
    pub async fn keep(
        &self,
        files: &mut Files<'_>,
        id: &str,
        folder: &HomeName,
        allowed: Option<Allowed>,
    ) -> Result<(), Error> {
        let grant = Grant { id: digest_of(id), folder: digest(folder), allowed };
        self.put(files, digest_of(id), Some(grant)).await
    }

    /// There is nothing left of the mod, so its folder is nobody's.
    pub async fn forget(&self, files: &mut Files<'_>, id: &str) -> Result<(), Error> {
        self.put(files, digest_of(id), None).await
    }

    /// Writes all of it again, with this in the place of what there was for the id. The file from before stays until the new
    /// one is whole.
    async fn put(&self, files: &mut Files<'_>, id: Digest, new: Option<Grant>) -> Result<(), Error> {
        let mut has_it = false;
        let old = self.each(files, |grant| has_it |= grant.id == id).await?;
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
        let books = self.vault.books();
        let book = match &old {
            Some(Old { book, .. }) => Book { written: book.written.checked_add(1).ok_or(Error::Full)?, ..*book },
            None => {
                let last = books.iter().map(|book| book.number).max().unwrap_or(0);
                let book = Book { number: last.checked_add(1).ok_or(Error::Full)?, written: 1 };
                self.vault.keep(book)?;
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
                if bytes[..16] == id {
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
        if is_new { Ok(()) } else { self.vault.keep(book) }
    }
}

/// The file from before.
struct Old {
    file: File,
    count: u32,
    book: Book,
}

fn write_head(count: u32, book: Book) -> [u8; HEAD] {
    let mut head = [0; HEAD];
    head[..8].copy_from_slice(&MARK);
    for (place, number) in head[8..].as_chunks_mut().0.iter_mut().zip([count, book.number, book.written]) {
        *place = number.to_le_bytes();
    }
    head
}

fn read_head(head: &[u8; HEAD]) -> Option<(u32, Book)> {
    let mut numbers = head.strip_prefix(&MARK)?.as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes));
    Some((numbers.next()?, Book { number: numbers.next()?, written: numbers.next()? }))
}

fn digest(name: &HomeName) -> Digest {
    digest_of_folder(name.as_str())
}
