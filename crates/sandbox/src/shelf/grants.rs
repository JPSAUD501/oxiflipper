// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::Card;
use oxiflipper_design::Text;
use oxiflipper_hash::{Sha256, sha256};
use oxiflipper_ports::{Files, mods::ModName};
use oxiflipper_storage::{Error, File};

use super::{
    path,
    tally::{Book, Tally},
};
use crate::package::{Allowed, Package};

pub(super) const FILE: &str = "/ext/.mods/allowed";
pub(super) const MARK: [u8; 8] = *b"OXIYES\0\x03";
/// The mark, how many there are, and the [`Book`].
pub(super) const HEAD: usize = 20;
pub(super) const SEAL: usize = 32;
/// No card has as many. It is so that nobody makes the device read for minutes.
pub(super) const MOST: u32 = 2048;
/// How many are read at a time.
const AT_ONCE: usize = 2;

/// The folder of a mod in `apps_data`, as it is named there.
pub(super) type HomeName = Text<HOME>;

pub(super) const HOME: usize = 48;
pub(super) const NAME: usize = 40;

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
    pub(super) tally: Tally<'a>,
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
    pub(super) const LENGTH: usize = 16 + 1 + HOME + 1 + NAME + 1 + Allowed::LENGTH;

    pub(super) fn from_bytes(bytes: &[u8; Self::LENGTH]) -> Option<Self> {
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

pub(super) fn digest_of(text: &str) -> Digest {
    part(&sha256(&[text.as_bytes()]))
}

/// Whatever the capitals, because the card finds the folder with any.
pub(super) fn is_same(one: &str, other: &str) -> bool {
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
    pub(super) fn seal(&self, inner: Sha256) -> [u8; SEAL] {
        sha256(&[&self.pad(0x5C), &inner.finish()])
    }

    pub(super) fn begin(&self) -> Sha256 {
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
    pub(super) async fn each(&self, files: &mut Files<'_>, each: &mut dyn FnMut(&Grant)) -> Result<Option<Old>, Error> {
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
}

/// The file from before.
pub(super) struct Old {
    pub file: File,
    pub count: u32,
    pub book: Book,
}

fn read_head(head: &[u8; HEAD]) -> Option<(u32, Book)> {
    let mut numbers = head.strip_prefix(&MARK)?.as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes));
    Some((numbers.next()?, Book { number: numbers.next()?, written: numbers.next()? }))
}
