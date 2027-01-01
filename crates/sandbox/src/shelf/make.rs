// SPDX-License-Identifier: GPL-3.0-only

//! Makes the list of the mods. That is only when one of them came or went, so the code for it is apart from what reads it.

use oxiflipper_calls::{Card, Families, LONGEST_CARD};
use oxiflipper_design::{Drawing, Line, Text};
use oxiflipper_hash::Sha256;
use oxiflipper_kit::Language;
use oxiflipper_ports::{
    Card as Port, Files, Path,
    mods::{Dots, ModName, Refusal, Trouble},
};
use oxiflipper_storage::{Error, Stamp};

use super::{
    APPS, OWN,
    file::{self, Reader, SCRIPT, both, has_end, refused},
    index::{FILE, HEAD, MARK, Mods, RAW, time},
    path,
    record::Record,
};
use crate::package::{self, Package};

/// How many mods the list can have. What is on the card beyond that is not in it.
const MOST: usize = 512;
/// How many folders of `apps` a person can choose from.
const GROUPS: usize = 64;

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

/// Equal ones stay as they came.
fn is_before(one: &str, other: &str) -> bool {
    one.chars().flat_map(char::to_lowercase).le(other.chars().flat_map(char::to_lowercase))
}

/// What it takes to make the list again.
pub struct Listing<'l> {
    pub(super) card: &'l dyn Port,
    pub(super) language: Language,
    pub(super) sorter: &'l mut Sorter,
    /// Of what is in `apps` now.
    pub(super) digest: &'l [u8; 32],
}

impl Listing<'_> {
    /// Reads the start of each package, and writes the list in the order of the names.
    pub async fn make(self) -> Result<u16, Trouble> {
        let card = self.card;
        let made = self.write().await;
        // It is only there for this.
        let _ = Files::new(card).delete(path(RAW).map_err(file::trouble)?).await;
        made
    }

    async fn write(self) -> Result<u16, Trouble> {
        let Self { card, language, sorter, digest } = self;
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
            let record = match record(card, place, inside, bytes, language, &mut room).await {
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
}

/// What the list says of a file. `path` is in `apps`, or wherever else it is.
async fn record(
    card: &dyn Port,
    whole: Path<'_>,
    path: &str,
    bytes: u32,
    language: Language,
    room: &mut [u8; LONGEST_CARD],
) -> Result<Record, Trouble> {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let mut record = Record {
        path: Text::whole(path).ok_or(Trouble::NotFound)?,
        name: Text::of(stem),
        id: Text::default(),
        purpose: Text::default(),
        folder: Text::default(),
        opens: Text::default(),
        explains: Families::default(),
        icon: None,
        bytes,
        refused: None,
        is_first: false,
    };
    if has_end(name, SCRIPT) {
        return Ok(record);
    }
    let looked = match Reader::open(card, whole).await {
        Ok(mut file) => Package::look(&mut file, room).await,
        Err(error) => Err(package::Refusal::Unread(error)),
    };
    match looked {
        Ok(package) => {
            let Card { id, name, purpose, folder, icon, opens, explains, .. } = package.card;
            // One with an id that is no name says nothing that can be believed.
            match Text::whole(id).filter(|_| !id.is_empty()) {
                Some(id) => record.id = id,
                None => (record.id, record.refused) = (Text::of(stem), Some(Refusal::Damaged)),
            }
            record.name = Text::of(both(name, language));
            record.purpose = Text::of(both(purpose, language));
            record.folder = Text::whole(folder).unwrap_or_default();
            record.opens = Text::whole(opens).unwrap_or_default();
            record.explains = explains;
            record.icon = icon.and_then(dots);
        }
        Err(refusal) => match refused(refusal) {
            Trouble::Refused(refusal) => (record.id, record.refused) = (Text::of(stem), Some(refusal)),
            // The card is there and this file is not right, which is so whatever of it cannot be read.
            Trouble::Failed => (record.id, record.refused) = (Text::of(stem), Some(Refusal::Damaged)),
            trouble => return Err(trouble),
        },
    }
    Ok(record)
}

fn dots(icon: Drawing<'_>) -> Option<Dots> {
    icon.bits().try_into().ok()
}
