// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_hash::Sha256;
use oxiflipper_kit::Language;
use oxiflipper_ports::{
    Card, Files,
    mods::{Key, Trouble},
};
use oxiflipper_storage::{Error, File, Stamp};
use oxiflipper_trash::{Seen, Walk};

use super::{APPS, Machine, file, make::Listing, path, record::Record};

pub(super) const FILE: &str = "/ext/.mods/list";
pub(super) const RAW: &str = "/ext/.mods/list.new";
pub(super) const MARK: [u8; 8] = *b"OXILST\0\x03";
pub(super) const HEAD: usize = 64;

/// The list of the mods, in a file on the card and in the order of the names. To make it, the start of every package has to
/// be read, so it is only made again when a file in `apps` changed. A folder of `apps` can have mods, and none is deeper.
pub(super) struct Index {
    /// How many there are, when nothing changed since somebody looked.
    count: Option<u16>,
}

/// What is in `apps` of what the list has, one after the other.
pub(super) struct Mods(Walk);

impl Mods {
    pub fn new() -> Self {
        Self(Walk::new(Line::of(APPS)))
    }

    /// The path of the next one in `apps`, with its size and its time.
    pub async fn next(&mut self, files: &mut Files<'_>) -> Result<Option<(&str, u32, Stamp)>, Error> {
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

pub(super) fn time(stamp: Stamp) -> (u16, [u8; 5]) {
    let Stamp { year, month, day, hour, minute, second } = stamp;
    (year, [month, day, hour, minute, second])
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

    /// How many there are, after it made the list again if it has to.
    pub async fn count(&mut self, card: &dyn Card, machine: &impl Machine) -> Result<u16, Trouble> {
        if let Some(count) = self.count {
            return Ok(count);
        }
        let mut files = Files::new(card);
        let language = machine.language();
        let (mut mods, mut digest) = (Mods::new(), Digest::new(language));
        while let Some((path, bytes, modified)) = mods.next(&mut files).await.map_err(file::trouble)? {
            digest.add(path, bytes, modified);
        }
        let digest = digest.0.finish();
        let count = match read_head(&mut files, &digest).await.map_err(file::trouble)? {
            Some(count) => count,
            None => {
                let mut sorter = machine.room().ok_or(Trouble::Failed)?;
                let listing = Listing { card, language, sorter: &mut sorter, digest: &digest };
                let count = machine.list(listing).await.unwrap_or(Err(Trouble::Failed));
                // It is only there for this.
                let _ = files.delete(path(RAW).map_err(file::trouble)?).await;
                count?
            }
        };
        self.count = Some(count);
        Ok(count)
    }
}

/// The file with the list, for [`read`].
pub(super) async fn open(files: &mut Files<'_>) -> Result<File, Trouble> {
    files.open(path(FILE).map_err(file::trouble)?).await.map_err(file::trouble)
}

pub(super) async fn read(files: &mut Files<'_>, list: &mut File, at: u16) -> Result<Record, Trouble> {
    let mut bytes = [0; Record::LENGTH];
    let place = (HEAD + usize::from(at) * Record::LENGTH) as u64;
    let count = files.read(list, place, &mut bytes).await.map_err(file::trouble)?;
    let record = (count == bytes.len()).then(|| Record::read(&bytes)).flatten();
    record.ok_or(Trouble::Failed)
}

/// Where the file of this one is, from `/ext` on.
pub(super) async fn path_of(card: &dyn Card, count: u16, key: &Key) -> Result<Line, Trouble> {
    let mut files = Files::new(card);
    let mut list = open(&mut files).await?;
    for at in 0..count {
        let record = read(&mut files, &mut list, at).await?;
        if record.key().as_ref() == Some(key) {
            return Ok(Line::from_format(format_args!("{APPS}/{}", record.path.as_str())));
        }
    }
    Err(Trouble::NotFound)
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
