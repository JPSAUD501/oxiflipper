// SPDX-License-Identifier: GPL-3.0-only

//! Makes the list of the mods. That is only when one of them came or went, so the code for it is apart from what reads it.

use oxiflipper_calls::{Card, LONGEST_CARD};
use oxiflipper_design::{Drawing, Line, Text};
use oxiflipper_hash::Sha256;
use oxiflipper_kit::Language;
use oxiflipper_ports::{
    Card as Port, Here, Missed, Path, PlainFiles, Stand, Stop, but,
    mods::{Dots, ModName, Refusal, Trouble},
};
use oxiflipper_storage::{Error, Stamp};

use super::{
    APPS, OWN,
    file::{SCRIPT, Stored, both, has_end},
    index::{FILE, HEAD, MARK, RAW, each, time},
    path,
    record::Record,
};
use crate::package::Package;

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
        let id = record.text(Record::ID);
        let kind = [u8::from(id.is_empty())];
        let id = if kind == [0] { id } else { record.text(Record::PATH) };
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
        let name = record.text(Record::NAME);
        let at = self.entries[..self.count].partition_point(|entry| is_before(entry.name.as_str(), name));
        self.entries[self.count] = Entry { name: Text::of(name), key, modified, raw };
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
    /// Reads the start of each package, writes the list in the order of the names, and says how many are in it.
    #[inline(never)]
    pub fn make(self, here: &dyn Here) -> Result<u16, Trouble> {
        let never = Stop::new();
        let files = PlainFiles::new(self.card, Stand::new(here, &never));
        let made = self.write(files);
        // It is only there for this.
        _ = path(RAW).map(|raw| files.delete(raw));
        made
    }

    fn write(self, files: PlainFiles<'_>) -> Result<u16, Trouble> {
        let Self { language, sorter, digest, .. } = self;
        files.make_folder(path(OWN)?).or_else(but(Error::Exists))?;
        files.delete(path(RAW)?).or_else(but(Error::NotFound))?;
        // While a file is saved no other can be opened, so this one is written where it stays.
        let mut to = files.create(path(RAW)?)?;
        let (mut raw, mut room, mut record) = (0_u16, [0; LONGEST_CARD], Record::EMPTY);
        each(files, &mut |inside, bytes, modified| {
            // What was taken away meanwhile, or has a path that is too long for the list, is not in it.
            match describe(&mut record, files, inside, bytes, language, &mut room) {
                Ok(()) if record.key().is_some() => {}
                Ok(()) | Err(Trouble::NotFound) => return Ok(()),
                Err(trouble) => return Err(trouble),
            }
            files.write(&mut to, u64::from(raw) * Record::LENGTH as u64, record.bytes())?;
            sorter.add(&record, modified, raw);
            raw = raw.checked_add(1).ok_or(Trouble::Full)?;
            Ok(())
        })?;
        let mut head = [0; HEAD];
        head[..8].copy_from_slice(&MARK);
        head[8..10].copy_from_slice(&(sorter.count as u16).to_le_bytes());
        head[HEAD - 32..].copy_from_slice(digest);
        files.save(path(FILE)?, &mut |saving| {
            saving.write(&head)?;
            for at in 0..sorter.count {
                let from = u64::from(sorter.entries[at].raw) * Record::LENGTH as u64;
                if files.read(&mut to, from, record.room())? < Record::LENGTH || !record.is_right() {
                    return Err(Error::Corrupt.into());
                }
                let is_first = sorter.is_first(record.group());
                record.set_is_first(is_first);
                saving.write(record.bytes())?;
            }
            Ok(())
        })?;
        Ok(sorter.count as u16)
    }
}

/// Writes down what the list says of a file in `apps`.
fn describe(
    record: &mut Record,
    files: PlainFiles<'_>,
    path: &str,
    bytes: u32,
    language: Language,
    room: &mut [u8; LONGEST_CARD],
) -> Result<(), Trouble> {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    *record = Record::EMPTY;
    if !record.set(Record::PATH, path) {
        return Err(Trouble::NotFound);
    }
    record.set(Record::NAME, Text::<40>::of(stem).as_str());
    record.set_size(bytes);
    if has_end(name, SCRIPT) {
        return Ok(());
    }
    let whole = Line::from_format(format_args!("{APPS}/{path}"));
    let stored = Path::named(whole.as_str()).map_err(Missed::from).and_then(|whole| Stored::open(files, whole));
    let looked = match stored {
        Ok(mut stored) => Package::look(&mut stored.on(files), room).map_err(Trouble::from),
        Err(missed) => Err(missed.into()),
    };
    let refused = match looked {
        Ok(package) => {
            let Card { id, name, purpose, folder, icon, opens, explains, .. } = package.card;
            record.set(Record::NAME, Text::<40>::of(both(name, language)).as_str());
            record.set(Record::PURPOSE, Text::<96>::of(both(purpose, language)).as_str());
            record.set(Record::FOLDER, folder);
            record.set(Record::OPENS, opens);
            record.set_explains(explains);
            if let Some(icon) = icon.and_then(dots) {
                record.set_icon(&icon);
            }
            // One with an id that is no name says nothing that can be believed.
            if !id.is_empty() && record.set(Record::ID, id) {
                return Ok(());
            }
            Refusal::Damaged
        }
        Err(Trouble::Refused(refusal)) => refusal,
        // The card is there and this file is not right, which is so whatever of it cannot be read.
        Err(Trouble::Failed) => Refusal::Damaged,
        Err(trouble) => return Err(trouble),
    };
    record.set(Record::ID, Text::<32>::of(stem).as_str());
    record.refuse(refused);
    Ok(())
}

fn dots(icon: Drawing<'_>) -> Option<Dots> {
    icon.bits().try_into().ok()
}
