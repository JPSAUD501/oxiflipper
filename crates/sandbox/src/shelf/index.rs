// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_design::Line;
use oxiflipper_hash::Sha256;
use oxiflipper_kit::Language;
use oxiflipper_ports::{
    Missed, PlainFiles,
    mods::{Key, Trouble},
};
use oxiflipper_storage::{Error, File, Place, Stamp};
use oxiflipper_trash::{
    join,
    plain::{Inside, first_inside},
    split,
};

use super::{APPS, file::is_listed, path, record::Record};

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

/// Shows each file in `apps` that the list has, with its path there, its size and its time.
pub(super) fn each(
    files: PlainFiles<'_>,
    show: &mut dyn FnMut(&str, u32, Stamp) -> Result<(), Trouble>,
) -> Result<(), Trouble> {
    let (mut folder, mut path) = (Line::of(APPS), Line::EMPTY);
    let mut from = Some(Place::START);
    // Where `apps` goes on after the folder of it that this is in.
    let mut around = None;
    loop {
        let Some(place) = from else {
            let Some(next) = around.take() else { return Ok(()) };
            (folder, from) = (Line::of(APPS), next);
            continue;
        };
        let (found, next) = match first_inside(files, &folder, place, &mut path) {
            // The card never had a mod, or the folder went away meanwhile.
            Err(Missed::Card(Error::NotFound)) => (None, None),
            // One folder that makes no sense takes none of the others with it.
            Err(Missed::Card(Error::Corrupt | Error::Damaged)) if around.is_some() => (None, None),
            found => found?,
        };
        from = next;
        let Some(Inside { info, is_cut: false, fits: true }) = found else { continue };
        let name = split(path.as_str()).1;
        if info.is_hidden || name.starts_with('.') {
            continue;
        }
        if info.is_folder && around.is_none() {
            folder.clone_from(&path);
            around = Some(from.replace(Place::START));
        } else if !info.is_folder && is_listed(name) {
            let path = path.as_str().get(APPS.len() + 1..).unwrap_or_default();
            show(path, u32::try_from(info.size).unwrap_or(u32::MAX), info.modified)?;
        }
    }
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

    /// How many there are. An error is what tells this state of the folder from another, for a [`Listing`](super::Listing),
    /// because the list is of another one.
    #[inline(never)]
    pub fn count(&mut self, files: PlainFiles<'_>, language: Language) -> Result<Result<u16, [u8; 32]>, Trouble> {
        if let Some(count) = self.count {
            return Ok(Ok(count));
        }
        let mut digest = Digest::new(language);
        each(files, &mut |path, bytes, modified| {
            digest.add(path, bytes, modified);
            Ok(())
        })?;
        let digest = digest.0.finish();
        self.count = read_head(files, &digest)?;
        Ok(self.count.ok_or(digest))
    }

    /// Somebody made the list, and there are as many in it.
    pub fn is_new(&mut self, count: u16) {
        self.count = Some(count);
    }
}

/// Whether the next one of the list is wanted too.
pub(super) type Next = Result<ControlFlow<()>, Trouble>;

/// The list on the card, which has as many mods.
pub(super) struct List<'f> {
    files: PlainFiles<'f>,
    file: File,
    count: u16,
}

impl<'f> List<'f> {
    pub fn open(files: PlainFiles<'f>, count: u16) -> Result<Self, Trouble> {
        Ok(Self { files, file: files.open(path(FILE)?)?, count })
    }

    /// Shows those from this one on, each with its place, until somebody has what they look for.
    pub fn each(&mut self, from: u16, show: &mut dyn FnMut(u16, &Record) -> Next) -> Result<(), Trouble> {
        let mut record = Record::EMPTY;
        for at in from..self.count {
            let place = (HEAD + usize::from(at) * Record::LENGTH) as u64;
            if self.files.read(&mut self.file, place, record.room())? < Record::LENGTH || !record.is_right() {
                return Err(Trouble::Failed);
            }
            if show(at, &record)?.is_break() {
                break;
            }
        }
        Ok(())
    }
}

/// Where the file of this one is, from `/ext` on.
#[inline(never)]
pub(super) fn path_of(files: PlainFiles<'_>, count: u16, key: &Key) -> Result<Line, Trouble> {
    let mut found = None;
    List::open(files, count)?.each(0, &mut |_, record| {
        if record.is(key) {
            found = join(APPS, record.text(Record::PATH));
            return Ok(ControlFlow::Break(()));
        }
        Ok(ControlFlow::Continue(()))
    })?;
    found.ok_or(Trouble::NotFound)
}

fn read_head(files: PlainFiles<'_>, digest: &[u8; 32]) -> Result<Option<u16>, Missed> {
    let mut list = match files.open(path(FILE)?) {
        Err(Missed::Card(Error::NotFound)) => return Ok(None),
        list => list?,
    };
    let mut head = [0; HEAD];
    let count = files.read(&mut list, 0, &mut head)?;
    let is_right = count == HEAD && head[..8] == MARK && head[HEAD - 32..] == *digest;
    let count = u16::from_le_bytes([head[8], head[9]]);
    let size = HEAD as u64 + u64::from(count) * Record::LENGTH as u64;
    Ok((is_right && list.size() == size).then_some(count))
}
