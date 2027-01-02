// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::Card;
use oxiflipper_design::Text;
use oxiflipper_hash::{Sha256, sha256};
use oxiflipper_ports::{Missed, PlainFiles};
use oxiflipper_storage::{Error, File};

use super::{
    path,
    record::Field,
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
/// The folder of a mod in `apps_data`, as it is named there.
pub(super) type HomeName = Text<48>;

type Digest = [u8; 16];

/// What the person allowed for one mod, and which folder is its own.
///
/// There is one for each folder. It belongs to the mod that was allowed with it first, and stays its own as long as this is
/// there. Another one that names the same folder gets one with a number behind the name, also when it has the same id,
/// unless the person says that it is a newer version of the first.
///
/// It is as it is in the file.
#[derive(Clone)]
pub(super) struct Grant([u8; Self::LENGTH]);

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
    pub own: Option<Grant>,
    /// They allowed another one, with the same id or folder, of which this could be a newer version.
    pub before: Option<Grant>,
    /// The folder that it has, or that it would get as a mod of its own. None is that its package names one that no folder
    /// can be.
    pub folder: Option<HomeName>,
}

impl Known {
    /// What the person allowed this file, as long as it is not deleted.
    pub fn allowed(&self) -> Option<Allowed> {
        self.own.as_ref().filter(|own| !own.is_deleted())?.allowed()
    }

    /// The same, whether it is deleted or not.
    pub fn own(&self) -> Option<&Grant> {
        self.own.as_ref()
    }
}

impl Grant {
    const FOLDER: Field = Field::new(size_of::<Digest>(), 48);
    const NAME: Field = Self::FOLDER.next(40);
    const IS_DELETED: usize = Self::NAME.end();
    pub(super) const LENGTH: usize = Self::IS_DELETED + 1 + Allowed::LENGTH;
    pub(super) const EMPTY: Self = Self([0; Self::LENGTH]);

    pub(super) fn new(id: &str, folder: &str, name: &str, allowed: &Allowed) -> Self {
        let mut grant = Self::EMPTY;
        grant.0[..size_of::<Digest>()].copy_from_slice(&digest_of(id));
        Self::FOLDER.put(&mut grant.0, folder);
        Self::NAME.put(&mut grant.0, Text::<40>::of(name).as_str());
        grant.set_allowed(allowed);
        grant
    }

    pub(super) const fn bytes(&self) -> &[u8; Self::LENGTH] {
        &self.0
    }

    /// Where the bytes of the file go. Nobody knows what is in them until [`is_right`](Self::is_right).
    pub(super) const fn room(&mut self) -> &mut [u8; Self::LENGTH] {
        &mut self.0
    }

    pub(super) fn is_right(&self) -> bool {
        Self::FOLDER.of(&self.0).is_some() && Self::NAME.of(&self.0).is_some() && self.allowed().is_some()
    }

    fn has_id(&self, id: &Digest) -> bool {
        self.0.starts_with(id)
    }

    pub(super) fn folder(&self) -> &str {
        Self::FOLDER.of(&self.0).unwrap_or_default()
    }

    /// What it was called, to ask about it.
    pub(super) fn name(&self) -> &str {
        Self::NAME.of(&self.0).unwrap_or_default()
    }

    /// The mod was deleted. It can come back from the trash, or its files are still there.
    pub(super) fn is_deleted(&self) -> bool {
        self.0[Self::IS_DELETED] != 0
    }

    pub(super) fn is_deleted_now(&mut self) {
        self.0[Self::IS_DELETED] = 1;
    }

    /// There is always one in a grant that [is right](Self::is_right).
    pub(super) fn allowed(&self) -> Option<Allowed> {
        Allowed::from_bytes(self.0.last_chunk()?)
    }

    pub(super) fn set_allowed(&mut self, allowed: &Allowed) {
        self.0[Self::IS_DELETED + 1..].copy_from_slice(&allowed.to_bytes());
    }

    /// How sure it is that this is what the package was before. 0 is that it has nothing to do with it. The folder says the
    /// least, because one of two mods with the same id has it with a number.
    fn is_like(&self, id: &Digest, card: &Card<'_>) -> u8 {
        let is_id = self.has_id(id);
        let is_folder = is_same(self.folder(), card.folder);
        if !is_id && !is_folder {
            return 0;
        }
        let has_name = [card.name.english, card.name.portuguese].contains(&self.name());
        u8::from(is_id) << 3 | u8::from(has_name) << 2 | u8::from(!self.is_deleted()) << 1 | u8::from(is_folder)
    }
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
    pub(super) fn each(&self, files: PlainFiles<'_>, each: &mut dyn FnMut(&Grant)) -> Result<Option<Old>, Missed> {
        let mut file = match files.open(path(FILE)?) {
            Err(Missed::Card(Error::NotFound)) => return Ok(None),
            file => file?,
        };
        let mut head = [0; HEAD];
        if files.read(&mut file, 0, &mut head)? < head.len() {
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
        let (mut grant, mut at) = (Grant::EMPTY, HEAD as u64);
        for _ in 0..count {
            if files.read(&mut file, at, grant.room())? < Grant::LENGTH {
                return Ok(None);
            }
            hash.update(grant.bytes());
            if grant.is_right() {
                each(&grant);
            }
            at += Grant::LENGTH as u64;
        }
        let mut seal = [0; SEAL];
        let is_whole = files.read(&mut file, at, &mut seal)? == SEAL;
        Ok((is_whole && seal == self.seal(hash)).then_some(Old { file, count, book }))
    }

    /// Finds what the person said about this package, and about one that it could be a newer version of. It is large, so it
    /// goes right where it stays, in which there is [nothing](Known::default) yet.
    #[inline(never)]
    pub fn find(&self, files: PlainFiles<'_>, package: &Package<'_>, known: &mut Known) -> Result<(), Missed> {
        let card = &package.card;
        let id = digest_of(card.id);
        let Known { own, before, folder } = known;
        let mut most = 0;
        let mut look = |grant: &Grant| {
            let is_like = grant.is_like(&id, card);
            if grant.has_id(&id) && grant.allowed().is_some_and(|allowed| package.is(&allowed)) {
                if own.as_ref().is_none_or(Grant::is_deleted) {
                    *own = Some(grant.clone());
                }
            } else if is_like > most {
                *before = Some(grant.clone());
                most = is_like;
            }
        };
        // Without the right seal nobody said any of it.
        if self.each(files, &mut look)?.is_none() {
            (*own, *before) = (None, None);
            *folder = folders(card.folder).next();
            return Ok(());
        }
        if let Some(own) = own {
            *before = None;
            *folder = Text::whole(own.folder());
            return Ok(());
        }
        for name in folders(card.folder) {
            let mut is_taken = false;
            let mut look = |grant: &Grant| is_taken |= is_same(grant.folder(), name.as_str());
            let is_right = self.each(files, &mut look)?.is_some();
            if !is_taken || !is_right {
                *folder = Some(name);
                return Ok(());
            }
        }
        *before = None;
        Ok(())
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
