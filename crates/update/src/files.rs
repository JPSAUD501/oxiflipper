// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;
use oxiflipper_stays::Stays;

use oxiflipper_hash::Sha256;
use oxiflipper_modules::{FOLDER as PARTS, Needed};
use oxiflipper_rescue::Path;
use oxiflipper_storage::{Error, File, Info, Place, split_path};

use crate::{
    Event, Files, LIST, Line, Lines, Md5, Problem, Reason, Sink, Step, Trash, Workspace,
    check::takes,
    progress::percent,
    read_archive,
    settings::{append, remove},
};

/// Where the new files wait until all of them are there.
pub const STAGING: &str = "update/.new";

/// Puts the files of a package on the card, in the place of those that came with the version before. Gives how many
/// files that the person had changed are in the trash now.
///
/// First all of the new ones are unpacked beside the old ones and compared with their list. Then those of the version
/// before go, and the new ones take their place. It can be cut anywhere and begins again: what is in its place already
/// is known by its sum, so it is not taken for a file of the person.
///
/// `room` is what [`check_files`](crate::check_files) counted for them, and `tell` gets how much of all of this is done,
/// in percent.
pub async fn put_files<F: Files>(
    files: &mut F,
    archive: &str,
    room: u64,
    work: &mut Workspace,
    tell: &mut dyn FnMut(Step, u8),
) -> Result<u32, Problem> {
    let unpacking = |reason| Step::Files.problem(reason).with(crate::Part::Resources);
    let cleaning = |reason| Step::Clean.problem(reason);

    /// How much is done when they are unpacked, and when they are compared.
    const UNPACKED: u8 = 60;
    const COMPARED: u8 = 80;
    let part = |from: u8, to: u8, done| from + (u16::from(to - from) * u16::from(percent(done, room)) / 100) as u8;

    tell(Step::Files, 0);
    delete_all(files, STAGING).await.map_err(unpacking)?;
    make_folders(files, STAGING).await.map_err(unpacking)?;
    make_folder(files, STAGING).await.map_err(unpacking)?;
    let mut unpacked = |done| tell(Step::Files, part(0, UNPACKED, done));
    let mut unpack = Unpack { file: None, done: 0, tell: &mut unpacked };
    read_archive(files, archive, work, &mut unpack).await.map_err(unpacking)?;
    let new_list = staged(LIST).map_err(unpacking)?;
    let (mut lines, mut done) = (Lines::open(files, &new_list).await.map_err(unpacking)?, 0);
    while let Some(line) = lines.next(files).await.map_err(unpacking)? {
        if let Line::File { sum, size, name } = line {
            tell(Step::Files, part(UNPACKED, COMPARED, done));
            done += takes(size);
            let there = sum_of(files, &staged(name).map_err(unpacking)?, work.desk().input).await.map_err(unpacking)?;
            if there != Some((sum, size)) {
                return Err(unpacking(Reason::Damaged));
            }
        }
    }

    tell(Step::Clean, COMPARED);
    // Nobody set the clock for the updater.
    let (mut kept, mut trash) = (0, Trash::new(Some("Oxiflipper"), None));
    let old = match Lines::open(files, LIST).await {
        Ok(lines) => Some(lines),
        Err(Reason::NotWhole) => None,
        Err(reason) => return Err(cleaning(reason)),
    };
    if let Some(mut lines) = old {
        loop {
            let line = match lines.next(files).await {
                Ok(Some(line)) => line,
                // It only says what can go. What comes has a list of its own, which is whole.
                Ok(None) | Err(Reason::Damaged) => break,
                Err(reason) => return Err(cleaning(reason)),
            };
            match line {
                Line::File { sum, name, .. } => {
                    kept += clean(files, name, sum, &mut trash, work.desk().input).await.map_err(cleaning)?
                }
                Line::Folder(name) => delete_empty(files, name).await.map_err(cleaning)?,
                Line::Version(_) | Line::Time(_) => {}
            }
        }
    }

    let (mut lines, mut done) = (Lines::open(files, &new_list).await.map_err(unpacking)?, 0);
    while let Some(line) = lines.next(files).await.map_err(unpacking)? {
        match line {
            Line::Folder(name) => {
                make_folders(files, name).await.map_err(unpacking)?;
                make_folder(files, name).await.map_err(unpacking)?;
            }
            Line::File { sum, size, name } => {
                tell(Step::Files, part(COMPARED, 100, done));
                done += takes(size);
                match sum_of(files, name, work.desk().input).await.map_err(unpacking)? {
                    Some((there, _)) if there == sum => continue,
                    Some(_) if is_part(name) => remove(files, name).await.map_err(unpacking)?,
                    // The person had a file there, and no list ever said that it was ours.
                    Some(_) => {
                        trash.take(files, name).await.map_err(unpacking)?;
                        kept += 1;
                    }
                    None => make_folders(files, name).await.map_err(unpacking)?,
                }
                let from = staged(name).map_err(unpacking)?;
                files.rename(&from, name).await.map_err(|error| unpacking(Reason::writing(error)))?;
            }
            Line::Version(_) | Line::Time(_) => {}
        }
    }
    files.replace(&new_list, LIST).await.map_err(|error| unpacking(Reason::writing(error)))?;
    delete_all(files, STAGING).await.map_err(unpacking)?;
    Ok(kept)
}

/// What [`repair_files`] did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Repaired {
    /// How many files were put back.
    pub back: u32,
    /// How many are not as they came. They were left, or went to the trash when ours were to take their place.
    pub changed: u32,
    /// How many of those that were put back are parts of the firmware.
    pub parts: u32,
    /// How many parts of the firmware are still not there, because the package is of another build.
    pub parts_missing: u32,
}

/// Puts back what came with a firmware and is not on the card any more, from the archive of its package. No file that is
/// there is touched, unless there is a `trash` for those that were changed, and ours take their place. Each of these is
/// given to `changed`.
///
/// `needed` is what this firmware loads from the card. It would never load one that is not exactly as it knows it, so
/// that is no file of the person, and is put back without a question.
///
/// It can be stopped anywhere, and what was put back until then stays.
pub async fn repair_files<F: Files>(
    files: &mut F,
    archive: &str,
    needed: Needed,
    mut trash: Option<&mut Trash<'_>>,
    work: &mut Workspace,
    changed: &mut dyn FnMut(&str),
) -> Result<Repaired, Problem> {
    let failed = |reason| Step::Files.problem(reason).with(crate::Part::Resources);
    delete_all(files, STAGING).await.map_err(failed)?;
    let mut done = Repaired::default();
    let were_missing = missing_parts(files, needed, work.desk().input).await.map_err(failed)?;
    let mut back = PutBack { file: None, count: 0 };
    read_archive(files, archive, work, &mut back).await.map_err(failed)?;
    let mut lines = Lines::open(files, LIST).await.map_err(failed)?;
    while let Some(line) = lines.next(files).await.map_err(failed)? {
        let Line::File { sum, name, .. } = line else { continue };
        if is_part(name) {
            continue;
        }
        if sum_of(files, name, work.desk().input).await.map_err(failed)?.is_none_or(|(there, _)| there == sum) {
            continue;
        }
        changed(name);
        done.changed += 1;
        if let Some(trash) = &mut trash {
            trash.take(files, name).await.map_err(failed)?;
        }
    }
    if trash.is_some() && done.changed > 0 {
        read_archive(files, archive, work, &mut back).await.map_err(failed)?;
    }
    delete_all(files, STAGING).await.map_err(failed)?;
    if were_missing > 0 {
        done.parts_missing = missing_parts(files, needed, work.desk().input).await.map_err(failed)?;
        done.parts = were_missing - done.parts_missing;
    }
    done.back = back.count;
    Ok(done)
}

/// Unpacks what is missing. A file is only there once it is whole. The list always takes the place of the old one, as it
/// is what says which files are ours.
struct PutBack {
    /// The one that is being written, and how much of it is there.
    file: Option<(File, Path, u64)>,
    count: u32,
}

/// Where a file waits until it is whole.
const HALF: &str = "update/.new/half";

impl<F: Files> Sink<F> for PutBack {
    async fn take(&mut self, files: &mut F, event: Event<'_>) -> Result<(), Reason> {
        match event {
            Event::Folder("") => {}
            Event::Folder(name) => {
                make_folders(files, name).await?;
                match files.stat(name).await {
                    Ok(_) => {}
                    Err(Error::NotFound) => make_folder(files, name).await?,
                    Err(error) => return Err(Reason::reading(error)),
                }
            }
            Event::File(name, _) => {
                self.file = None;
                let is_missing = match files.stat(name).await {
                    Ok(_) => false,
                    Err(Error::NotFound | Error::NotAFolder) => true,
                    Err(error) => return Err(Reason::reading(error)),
                };
                if is_missing || name == LIST {
                    make_folders(files, HALF).await?;
                    let path = Path::of(&[name]).ok_or(Reason::CardWrite)?;
                    remove(files, HALF).await?;
                    self.file = Some((files.create(HALF).await.map_err(Reason::writing)?, path, 0));
                    self.count += u32::from(is_missing && name != LIST);
                }
            }
            Event::Bytes(bytes) => {
                if let Some((file, _, at)) = &mut self.file {
                    append(files, file, at, bytes).await?;
                }
            }
            Event::End => {
                if let Some((_, path, _)) = self.file.take() {
                    make_folders(files, &path).await?;
                    files.replace(HALF, &path).await.map_err(Reason::writing)?;
                }
            }
        }
        Ok(())
    }
}

fn staged(name: &str) -> Result<Path, Reason> {
    Path::of(&[STAGING, "/", name]).ok_or(Reason::CardWrite)
}

/// Takes away a file of the version before. One that the new version has too stays until its turn, as it can be the same.
/// Gives how many went to the trash.
async fn clean<F: Files>(
    files: &mut F,
    name: &str,
    old: [u8; 16],
    trash: &mut Trash<'_>,
    room: &mut [u8],
) -> Result<u32, Reason> {
    let Some((there, _)) = sum_of(files, name, room).await? else { return Ok(0) };
    let new = sum_of(files, &staged(name)?, room).await?.map(|(sum, _)| sum);
    if new == Some(there) {
        return Ok(0);
    }
    if there == old || is_part(name) {
        // Between this and its place being taken again, a cut only costs that the next run puts it there.
        remove(files, name).await?;
        return Ok(0);
    }
    trash.take(files, name).await?;
    Ok(1)
}

/// Whether it is a part of the firmware, which nobody has a reason to change.
fn is_part(name: &str) -> bool {
    name.strip_prefix(PARTS).is_some_and(|rest| rest.starts_with('/'))
}

/// How many parts of the firmware are not there as it knows them. One that is another goes, so that its place is free.
async fn missing_parts<F: Files>(files: &mut F, needed: Needed, room: &mut [u8]) -> Result<u32, Reason> {
    let mut missing = 0;
    for (_, part) in needed.files() {
        let path = Path::of(&[PARTS, "/", part.name]).ok_or(Reason::CardWrite)?;
        let mut sum = Sha256::new();
        let is_there = read_all(files, &path, room, &mut |bytes| sum.update(bytes)).await?.is_some();
        if is_there && sum.finish() == part.hash {
            continue;
        }
        missing += 1;
        if is_there {
            remove(files, &path).await?;
        }
    }
    Ok(missing)
}

/// The sum and the size of a file. None when there is none.
async fn sum_of<F: Files>(files: &mut F, path: &str, room: &mut [u8]) -> Result<Option<([u8; 16], u64)>, Reason> {
    let mut sum = Md5::new();
    let size = read_all(files, path, room, &mut |bytes| sum.add(bytes)).await?;
    Ok(size.map(|size| (sum.sum(), size)))
}

/// Gives each piece of a file, and then its size. None when there is no such file.
async fn read_all<F: Files>(
    files: &mut F,
    path: &str,
    room: &mut [u8],
    each: &mut dyn FnMut(&[u8]),
) -> Result<Option<u64>, Reason> {
    let mut file = match files.open(path).await {
        Ok(file) => file,
        Err(Error::NotFound | Error::NotAFolder | Error::IsAFolder) => return Ok(None),
        Err(error) => return Err(Reason::reading(error)),
    };
    let mut at = 0;
    loop {
        let count = files.read(&mut file, at, room).await.map_err(Reason::reading)?;
        if count == 0 {
            return Ok(Some(at));
        }
        each(&room[..count]);
        at += count as u64;
    }
}

pub(crate) async fn make_folder<F: Files>(files: &mut F, path: &str) -> Result<(), Reason> {
    match files.make_folder(path).await {
        Ok(()) | Err(Error::Exists) => Ok(()),
        Err(error) => Err(Reason::writing(error)),
    }
}

/// Makes the folders that something is in.
pub(crate) async fn make_folders<F: Files>(files: &mut F, path: &str) -> Result<(), Reason> {
    for (at, _) in path.match_indices('/') {
        make_folder(files, &path[..at]).await?;
    }
    Ok(())
}

/// Deletes a folder if nothing is in it, and then those that it was in. A list names a folder before what is in it, so
/// the outer ones only become empty after their own turn.
async fn delete_empty<F: Files>(files: &mut F, path: &str) -> Result<(), Reason> {
    let mut path = path;
    loop {
        // The person can have a file there now.
        if files.stat(path).await.is_ok_and(|info| !info.is_folder) {
            return Ok(());
        }
        match files.delete(path).await {
            Ok(()) => {}
            Err(Error::NotFound | Error::NotEmpty | Error::NotAFolder) => return Ok(()),
            Err(error) => return Err(Reason::writing(error)),
        }
        let (outer, _) = split_path(path).unwrap_or_default();
        if outer.is_empty() {
            return Ok(());
        }
        path = outer;
    }
}

/// Deletes a folder with all that is in it, without a list of it in memory: it goes down to the first thing that can be
/// deleted, and begins again.
async fn delete_all<F: Files>(files: &mut F, folder: &str) -> Result<(), Reason> {
    let mut path = Path::of(&[folder]).ok_or(Reason::CardWrite)?;
    loop {
        let mut inside = None;
        let mut each = |name: &str, info: Info| {
            inside = Path::of(&[&path, "/", name]).filter(|_| !name.is_empty()).map(|path| (path, info.is_folder));
            ControlFlow::Break(())
        };
        match files.list(&path, Place::START, &mut each).await {
            Ok(None) if inside.is_none() => {
                files.delete(&path).await.map_err(Reason::writing)?;
                if *path == *folder {
                    return Ok(());
                }
                let (outer, _) = split_path(&path).unwrap_or_default();
                path = Path::of(&[outer]).ok_or(Reason::CardWrite)?;
            }
            Ok(_) => match inside.ok_or(Reason::CardWrite)? {
                (inside, true) => path = inside,
                (inside, false) => files.delete(&inside).await.map_err(Reason::writing)?,
            },
            Err(Error::NotFound) if *path == *folder => return Ok(()),
            Err(error) => return Err(Reason::writing(error)),
        }
    }
}

struct Unpack<'t> {
    file: Option<(File, u64)>,
    /// The room of the files that came until now.
    done: u64,
    tell: &'t mut dyn FnMut(u64),
}

impl<F: Files> Sink<F> for Unpack<'_> {
    async fn take(&mut self, files: &mut F, event: Event<'_>) -> Result<(), Reason> {
        match event {
            Event::Folder("") | Event::End => self.file = None,
            Event::Folder(name) => {
                let path = staged(name)?;
                make_folders(files, &path).await?;
                make_folder(files, &path).await?;
            }
            Event::File(name, size) => {
                self.done += takes(size);
                let path = staged(name)?;
                make_folders(files, &path).await?;
                self.file = Some((files.create(&path).await.map_err(Reason::writing)?, 0));
            }
            Event::Bytes(bytes) => {
                (self.tell)(self.done);
                if let Some((file, at)) = &mut self.file {
                    append(files, file, at, bytes).await?;
                }
            }
        }
        Ok(())
    }
}
