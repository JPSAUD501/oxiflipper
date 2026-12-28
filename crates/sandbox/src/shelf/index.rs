// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::LONGEST_CARD;
use oxiflipper_design::Line;
use oxiflipper_hash::Sha256;
use oxiflipper_kit::Language;
use oxiflipper_ports::{
    Card, Files,
    mods::{Key, ModName, Trouble},
};
use oxiflipper_storage::{Error, File, Stamp};
use oxiflipper_trash::{Seen, Walk};

use super::{APPS, OWN, file, path, record::Record};
use crate::apart::apart;

const FILE: &str = "/ext/.mods/list";
const RAW: &str = "/ext/.mods/list.new";
const MARK: [u8; 8] = *b"OXILST\0\x01";
const HEAD: usize = 64;
/// How many mods the list can have. What is on the card beyond that is not in it.
const MOST: usize = 512;
/// How many folders of `apps` a person can choose from.
const GROUPS: usize = 64;

/// The list of the mods, in a file on the card and in the order of the names. To make it, the start of every package has to
/// be read, so it is only made again when a file in `apps` changed. A folder of `apps` can have mods, and none is deeper.
pub(super) struct Index {
    /// How many there are, when nothing changed since somebody looked.
    count: Option<u16>,
}

/// Where the mods are put in order. It is large, and only needed while the list is made.
pub struct Sorter {
    entries: [Entry; MOST],
    count: usize,
    groups: [u32; GROUPS],
}

#[derive(Clone)]
struct Entry {
    name: ModName,
    /// Of its key. Two files with one are the same mod.
    key: [u8; 8],
    modified: Stamp,
    /// The place that it has in the list without an order.
    raw: u16,
}

impl Sorter {
    pub const EMPTY: Self = Self {
        entries: [const {
            let modified = Stamp { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0 };
            Entry { name: ModName::EMPTY, key: [0; 8], modified, raw: 0 }
        }; MOST],
        count: 0,
        groups: [0; GROUPS],
    };

    /// The newest file of a mod is the one in the list.
    fn add(&mut self, record: &Record, modified: Stamp, raw: u16) {
        let kind = [u8::from(record.id.as_str().is_empty())];
        let id = if kind == [0] { record.id.as_str() } else { record.path.as_str() };
        let key = oxiflipper_hash::sha256(&[&kind, id.as_bytes()]);
        let key = [key[0], key[1], key[2], key[3], key[4], key[5], key[6], key[7]];
        if let Some(at) = self.entries[..self.count].iter().position(|entry| entry.key == key) {
            if time(self.entries[at].modified) >= time(modified) {
                return;
            }
            self.entries[at..self.count].rotate_left(1);
            self.count -= 1;
        }
        if self.count == MOST {
            return;
        }
        let name = &record.name;
        let at = self.entries[..self.count].partition_point(|entry| is_before(entry.name.as_str(), name.as_str()));
        self.entries[self.count] = Entry { name: name.clone(), key, modified, raw };
        self.count += 1;
        self.entries[at..self.count].rotate_right(1);
    }

    /// Whether nobody asked for this folder before.
    fn is_first(&mut self, group: &str) -> bool {
        let mut hash = Sha256::new();
        group.bytes().for_each(|byte| hash.update(&[byte.to_ascii_lowercase()]));
        let [a, b, c, d, ..] = hash.finish();
        // A zero is an empty place.
        let group = u32::from_le_bytes([a, b, c, d]) | 1;
        match self.groups.iter_mut().find(|other| **other == group || **other == 0) {
            Some(place) => core::mem::replace(place, group) == 0,
            None => false,
        }
    }
}

fn time(stamp: Stamp) -> (u16, [u8; 5]) {
    let Stamp { year, month, day, hour, minute, second } = stamp;
    (year, [month, day, hour, minute, second])
}

/// Equal ones stay as they came.
fn is_before(one: &str, other: &str) -> bool {
    one.chars().flat_map(char::to_lowercase).le(other.chars().flat_map(char::to_lowercase))
}

/// What is in `apps` of what the list has, one after the other.
struct Mods(Walk);

impl Mods {
    fn new() -> Self {
        Self(Walk::new(Line::of(APPS)))
    }

    /// The path of the next one in `apps`, with its size and its time.
    async fn next(&mut self, files: &mut Files<'_>) -> Result<Option<(&str, u32, Stamp)>, Error> {
        loop {
            match self.0.next(files).await {
                Ok(Some(Seen::Folder(info))) => {
                    let inside = in_apps(self.0.path());
                    if info.is_hidden || inside.contains('/') || inside.starts_with('.') {
                        self.0.skip();
                    }
                }
                Ok(Some(Seen::File(info))) => {
                    let name = in_apps(self.0.path());
                    let name = name.rsplit_once('/').map_or(name, |(_, name)| name);
                    if !info.is_hidden && !name.starts_with('.') && file::is_listed(name) {
                        let bytes = u32::try_from(info.size).unwrap_or(u32::MAX);
                        return Ok(Some((in_apps(self.0.path()), bytes, info.modified)));
                    }
                }
                Ok(Some(Seen::Left | Seen::TooLong(_))) => {}
                Ok(None) => return Ok(None),
                // The card never had a mod, or the folder went away meanwhile.
                Err(Error::NotFound) => {}
                // One folder that makes no sense takes none of the others with it.
                Err(Error::Corrupt | Error::Damaged) if !in_apps(self.0.path()).is_empty() => {}
                Err(error) => return Err(error),
            }
        }
    }
}

fn in_apps(path: &str) -> &str {
    path.strip_prefix(APPS).and_then(|path| path.strip_prefix('/')).unwrap_or_default()
}

/// What tells one state of the folder from another.
struct Digest(Sha256);

impl Digest {
    fn new(language: Language) -> Self {
        let mut hash = Sha256::new();
        hash.update(&[language as u8]);
        hash.update(env!("CARGO_PKG_VERSION").as_bytes());
        Self(hash)
    }

    fn add(&mut self, path: &str, bytes: u32, modified: Stamp) {
        let (year, rest) = time(modified);
        self.0.update(&[path.len() as u8]);
        self.0.update(path.as_bytes());
        self.0.update(&bytes.to_le_bytes());
        self.0.update(&year.to_le_bytes());
        self.0.update(&rest);
    }
}

impl Index {
    pub const fn new() -> Self {
        Self { count: None }
    }

    /// Somebody may have changed what is in `apps`.
    pub fn look_again(&mut self) {
        self.count = None;
    }

    /// How many there are, after it made the list again if it has to. `room` gives where to put them in order.
    pub async fn count<R: core::ops::DerefMut<Target = Sorter>>(
        &mut self,
        card: &dyn Card,
        language: Language,
        room: impl FnOnce() -> Option<R>,
    ) -> Result<u16, Trouble> {
        if let Some(count) = self.count {
            return Ok(count);
        }
        let mut files = Files::new(card);
        let (mut mods, mut digest) = (Mods::new(), Digest::new(language));
        while let Some((path, bytes, modified)) = mods.next(&mut files).await.map_err(file::trouble)? {
            digest.add(path, bytes, modified);
        }
        let digest = digest.0.finish();
        let count = match read_head(&mut files, &digest).await.map_err(file::trouble)? {
            Some(count) => count,
            None => {
                let mut sorter = room().ok_or(Trouble::Failed)?;
                let count = apart(|| make(card, language, &mut sorter, &digest)).await;
                // It is only there for this.
                let _ = files.delete(path(RAW).map_err(file::trouble)?).await;
                count?
            }
        };
        self.count = Some(count);
        Ok(count)
    }

    /// The file with the list, for [`Self::read`].
    pub async fn open(&self, files: &mut Files<'_>) -> Result<File, Trouble> {
        files.open(path(FILE).map_err(file::trouble)?).await.map_err(file::trouble)
    }

    pub async fn read(&self, files: &mut Files<'_>, list: &mut File, at: u16) -> Result<Record, Trouble> {
        let mut bytes = [0; Record::LENGTH];
        let place = (HEAD + usize::from(at) * Record::LENGTH) as u64;
        let count = files.read(list, place, &mut bytes).await.map_err(file::trouble)?;
        let record = (count == bytes.len()).then(|| Record::read(&bytes)).flatten();
        record.ok_or(Trouble::Failed)
    }

    /// The path in `apps` of the one with this key.
    pub async fn find(&self, files: &mut Files<'_>, count: u16, key: &Key) -> Result<Record, Trouble> {
        let mut list = self.open(files).await?;
        for at in 0..count {
            let record = self.read(files, &mut list, at).await?;
            if record.key().as_ref() == Some(key) {
                return Ok(record);
            }
        }
        Err(Trouble::NotFound)
    }
}

async fn read_head(files: &mut Files<'_>, digest: &[u8; 32]) -> Result<Option<u16>, Error> {
    let mut list = match files.open(path(FILE)?).await {
        Ok(list) => list,
        Err(Error::NotFound) => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut head = [0; HEAD];
    let count = files.read(&mut list, 0, &mut head).await?;
    let is_right = count == HEAD && head[..8] == MARK && head[HEAD - 32..] == *digest;
    let count = u16::from_le_bytes([head[8], head[9]]);
    let size = HEAD as u64 + u64::from(count) * Record::LENGTH as u64;
    Ok((is_right && list.size() == size).then_some(count))
}

/// Reads the start of each package, and writes the list in the order of the names.
async fn make(card: &dyn Card, language: Language, sorter: &mut Sorter, digest: &[u8; 32]) -> Result<u16, Trouble> {
    let mut files = Files::new(card);
    match files.make_folder(path(OWN).map_err(file::trouble)?).await {
        Ok(()) | Err(Error::Exists) => {}
        Err(error) => return Err(file::trouble(error)),
    }
    let mut mods = Mods::new();
    let mut raw = 0_u16;
    // While a file is saved no other can be opened, so this one is written where it stays.
    let mut to = match files.create(path(RAW).map_err(file::trouble)?).await {
        Err(Error::Exists) => {
            files.delete(path(RAW).map_err(file::trouble)?).await.map_err(file::trouble)?;
            files.create(path(RAW).map_err(file::trouble)?).await
        }
        to => to,
    }
    .map_err(file::trouble)?;
    let mut room = [0; LONGEST_CARD];
    while let Some((inside, bytes, modified)) = mods.next(&mut files).await.map_err(file::trouble)? {
        let whole = Line::from_format(format_args!("{APPS}/{inside}"));
        // What was taken away meanwhile, or has a path that is too long for the list, is not in it.
        let place = path(whole.as_str()).map_err(file::trouble)?;
        let record = match file::record(card, place, inside, bytes, language, &mut room).await {
            Ok(record) if record.key().is_some() => record,
            Ok(_) | Err(Trouble::NotFound) => continue,
            Err(trouble) => return Err(trouble),
        };
        let at = u64::from(raw) * Record::LENGTH as u64;
        files.write(&mut to, at, &record.write()).await.map_err(file::trouble)?;
        sorter.add(&record, modified, raw);
        raw = raw.checked_add(1).ok_or(Trouble::Full)?;
    }
    let mut head = [0; HEAD];
    head[..8].copy_from_slice(&MARK);
    head[8..10].copy_from_slice(&(sorter.count as u16).to_le_bytes());
    head[HEAD - 32..].copy_from_slice(digest);
    let mut saving = files.save(path(FILE).map_err(file::trouble)?).await.map_err(file::trouble)?;
    saving.write(&head).await.map_err(file::trouble)?;
    for at in 0..sorter.count {
        let mut bytes = [0; Record::LENGTH];
        let from = u64::from(sorter.entries[at].raw) * Record::LENGTH as u64;
        saving.read(&mut to, from, &mut bytes).await.map_err(file::trouble)?;
        let mut record = Record::read(&bytes).ok_or(Trouble::Failed)?;
        record.is_first = sorter.is_first(record.group());
        saving.write(&record.write()).await.map_err(file::trouble)?;
    }
    saving.finish().await.map_err(file::trouble)?;
    Ok(sorter.count as u16)
}
