// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::Card;
use oxiflipper_design::Text;
use oxiflipper_hash::{Sha256, sha256};
use oxiflipper_ports::{Files, mods::ModName};
use oxiflipper_storage::{Error, File};

use super::{
    OWN, path,
    tally::{Book, Tally},
};
use crate::package::{Allowed, Package};

const FILE: &str = "/ext/.mods/allowed";
const MARK: [u8; 8] = *b"OXIYES\0\x03";
/// The mark, how many there are, and the [`Book`].
const HEAD: usize = 20;
const SEAL: usize = 32;
/// No card has as many. It is so that nobody makes the device read for minutes.
const MOST: u32 = 2048;
/// How many are read at a time.
const AT_ONCE: usize = 2;

/// The folder of a mod in `apps_data`, as it is named there.
pub(super) type HomeName = Text<HOME>;

const HOME: usize = 48;
const NAME: usize = 40;

type Digest = [u8; 16];

/// What the person allowed for one mod, and which folder is its own.
///
/// There is one for each folder. It belongs to the mod that was allowed with it first, and stays its own as long as this is
/// there. Another one that names the same folder gets one with a number behind the name, also when it has the same id,
/// unless the person says that it is a newer version of the first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Grant {
    pub id: Digest,
    pub folder: HomeName,
    /// What it was called, to ask about it.
    pub name: ModName,
    pub allowed: Allowed,
    /// The mod was deleted. It can come back from the trash, or its files are still there.
    pub is_deleted: bool,
}

/// All that the person allowed, in a file on the card with the mods. A mod with the right to change files and a program
/// both get at the card, so the file has a seal that only this device can make. One without the right seal is as if there
/// was none, and the person is asked again. So they are on another device too, which has another secret.
///
/// An older file of the same device has the right seal too. So the device keeps how often it wrote the one on this card,
/// and one that was written less often is as if there was none: what the person took back stays taken back.
pub(super) struct Grants<'a> {
    tally: Tally<'a>,
}

/// What is known of one package.
#[derive(Clone, Default)]
pub(super) struct Known {
    /// The person allowed this very file.
    own: Option<Grant>,
    /// They allowed another one, with the same id or folder, of which this could be a newer version.
    pub before: Option<Grant>,
    /// The folder that it has, or that it would get as a mod of its own. None is that its package names one that no folder
    /// can be.
    pub folder: Option<HomeName>,
}

impl Known {
    /// What the person allowed this file, as long as it is not deleted.
    pub fn allowed(&self) -> Option<Allowed> {
        self.own.as_ref().filter(|own| !own.is_deleted).map(|own| own.allowed)
    }

    /// The same, whether it is deleted or not.
    pub fn own(&self) -> Option<&Grant> {
        self.own.as_ref()
    }
}

impl Grant {
    const LENGTH: usize = 16 + 1 + HOME + 1 + NAME + 1 + Allowed::LENGTH;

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

    fn from_bytes(bytes: &[u8; Self::LENGTH]) -> Option<Self> {
        let (id, rest) = bytes.split_first_chunk()?;
        let (folder, rest) = text(rest, HOME)?;
        let (name, rest) = text(rest, NAME)?;
        let (is_deleted, allowed) = rest.split_first()?;
        Some(Self {
            id: *id,
            folder: Text::whole(folder)?,
            name: Text::whole(name)?,
            allowed: Allowed::from_bytes(allowed.try_into().ok()?)?,
            is_deleted: *is_deleted != 0,
        })
    }

    /// How sure it is that this is what the package was before. 0 is that it has nothing to do with it. The folder says the
    /// least, because one of two mods with the same id has it with a number.
    fn is_like(&self, id: &Digest, card: &Card<'_>) -> u8 {
        let is_id = self.id == *id;
        let is_folder = is_same(self.folder.as_str(), card.folder);
        if !is_id && !is_folder {
            return 0;
        }
        let has_name = [card.name.english, card.name.portuguese].contains(&self.name.as_str());
        u8::from(is_id) << 3 | u8::from(has_name) << 2 | u8::from(!self.is_deleted) << 1 | u8::from(is_folder)
    }
}

/// One with its length before it, in this much room, and what comes after that.
fn text(bytes: &[u8], room: usize) -> Option<(&str, &[u8])> {
    let (length, rest) = bytes.split_first()?;
    let (text, rest) = rest.split_at_checked(room)?;
    Some((str::from_utf8(text.get(..usize::from(*length))?).ok()?, rest))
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
fn is_same(one: &str, other: &str) -> bool {
    one.chars().flat_map(char::to_lowercase).eq(other.chars().flat_map(char::to_lowercase))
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
    pub const fn new(tally: Tally<'a>) -> Self {
        Self { tally }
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
        pad.iter_mut().zip(self.tally.secret()).for_each(|(to, byte)| *to ^= byte);
        pad
    }

    /// Gives each of them, and only then says whether the seal is right and the file the last one. With no file there are
    /// none.
    async fn each(&self, files: &mut Files<'_>, each: &mut dyn FnMut(&Grant)) -> Result<Option<Old>, Error> {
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
        let is_last = self.tally.books().iter().any(|kept| kept.number == book.number && kept.written <= book.written);
        if !is_last || book.number == 0 {
            return Ok(None);
        }
        let mut hash = self.begin();
        hash.update(&head);
        let mut bytes = [0; AT_ONCE * Grant::LENGTH];
        let mut at = HEAD as u64;
        let mut left = count as usize * Grant::LENGTH;
        while left > 0 {
            let part = &mut bytes[..left.min(AT_ONCE * Grant::LENGTH)];
            if files.read(&mut file, at, part).await? < part.len() {
                return Ok(None);
            }
            hash.update(part);
            part.as_chunks().0.iter().filter_map(Grant::from_bytes).for_each(|grant| each(&grant));
            at += part.len() as u64;
            left -= part.len();
        }
        let mut seal = [0; SEAL];
        let is_whole = files.read(&mut file, at, &mut seal).await? == SEAL;
        Ok((is_whole && seal == self.seal(hash)).then_some(Old { file, count, book }))
    }

    /// What the person said about this package, and about one that it could be a newer version of.
    pub async fn find(&self, files: &mut Files<'_>, package: &Package<'_>) -> Result<Known, Error> {
        let card = &package.card;
        let id = digest_of(card.id);
        let (mut own, mut before, mut most) = (None, None, 0);
        let mut look = |grant: &Grant| {
            let is_like = grant.is_like(&id, card);
            if grant.id == id && package.is(&grant.allowed) {
                if own.as_ref().is_none_or(|own: &Grant| own.is_deleted) {
                    own = Some(grant.clone());
                }
            } else if is_like > most {
                (before, most) = (Some(grant.clone()), is_like);
            }
        };
        if self.each(files, &mut look).await?.is_none() {
            return Ok(Known { folder: folders(card.folder).next(), ..Known::default() });
        }
        if let Some(own) = own {
            return Ok(Known { folder: Some(own.folder.clone()), own: Some(own), before: None });
        }
        for name in folders(card.folder) {
            let mut is_taken = false;
            let mut look = |grant: &Grant| is_taken |= is_same(grant.folder.as_str(), name.as_str());
            let is_right = self.each(files, &mut look).await?.is_some();
            if !is_taken || !is_right {
                return Ok(Known { own: None, before, folder: Some(name) });
            }
        }
        Ok(Known::default())
    }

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
