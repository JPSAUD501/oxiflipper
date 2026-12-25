// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_design::Line;
use oxiflipper_ports::{Files, Path, Stop};
use oxiflipper_storage::{Error, Info};

use crate::{
    folders::{Seen, Walk, clear, family, find_free, first, join, make_way, split},
    tar,
};

/// Where a copy is until it is whole, so that no half of one is ever in the folder that the person chose. What was left
/// there when the power went is cleared before the next one.
const HALF: &str = "/ext/.copy";

/// Between two looks at the stop, and two steps of the bar.
const PIECE: u64 = 16 * 1024;

/// How a long job ended when nothing went wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Whole,
    /// It was told to, and nothing of it is left.
    Stopped,
}

/// Copies a file, or a folder with all that is in it, and what belongs to it. Nothing may have the new name yet. It is there
/// whole, or not at all. `each` hears how many bytes were copied by now.
pub async fn copy(
    files: &mut Files<'_>,
    from: &str,
    to: &str,
    parts: &[&str],
    stop: &Stop,
    each: &mut dyn FnMut(u64),
) -> Result<End, Error> {
    sweep(files).await?;
    let half = join(HALF, split(from).1).ok_or(Error::BadName)?;
    let mut end = copy_beside(files, from, parts, stop, each).await;
    if end == Ok(End::Whole) {
        end = carry(files, half.as_str(), to, parts).await.map(|()| End::Whole);
    }
    tidy(files, end).await
}

async fn copy_beside(
    files: &mut Files<'_>,
    from: &str,
    parts: &[&str],
    stop: &Stop,
    each: &mut dyn FnMut(u64),
) -> Result<End, Error> {
    files.make_folder(Path::named(HALF)?).await?;
    let folder = split(from).0.len();
    let mut job = Job { stop, each, done: 0 };
    for (at, part) in family(from, parts).enumerate() {
        let part = part.ok_or(Error::BadName)?;
        let info = match files.stat(Path::named(part.as_str())?).await {
            // Not every thing has all of its parts.
            Err(Error::NotFound) if at > 0 => continue,
            info => info?,
        };
        if !info.is_folder {
            if job.copy_file(files, part.as_str(), &half_of(part.as_str(), folder)?).await? == End::Stopped {
                return Ok(End::Stopped);
            }
            continue;
        }
        files.make_folder(Path::named(half_of(part.as_str(), folder)?.as_str())?).await?;
        let mut walk = Walk::new(part);
        while let Some(seen) = walk.next(files).await? {
            let half = match seen {
                Seen::Left => continue,
                Seen::TooLong(_) => return Err(Error::BadName),
                Seen::File(_) | Seen::Folder(_) => half_of(walk.path(), folder)?,
            };
            if stop.is_stopped() {
                return Ok(End::Stopped);
            }
            if let Seen::Folder(_) = seen {
                files.make_folder(Path::named(half.as_str())?).await?;
            } else if job.copy_file(files, walk.path(), &half).await? == End::Stopped {
                return Ok(End::Stopped);
            }
        }
    }
    Ok(End::Whole)
}

/// Where a path of the thing is while it is copied. `folder` is how long the path of the folder is that the thing is in.
fn half_of(path: &str, folder: usize) -> Result<Line, Error> {
    join(HALF, path.get(folder + 1..).unwrap_or_default()).ok_or(Error::BadName)
}

struct Job<'a> {
    stop: &'a Stop,
    each: &'a mut dyn FnMut(u64),
    done: u64,
}

impl Job<'_> {
    async fn copy_file(&mut self, files: &mut Files<'_>, from: &str, to: &Line) -> Result<End, Error> {
        let mut file = files.open(Path::named(from)?).await?;
        let size = file.size();
        self.copy_part(files, &mut file, 0..size, to).await
    }

    async fn copy_part(
        &mut self,
        files: &mut Files<'_>,
        file: &mut oxiflipper_storage::File,
        range: core::ops::Range<u64>,
        to: &Line,
    ) -> Result<End, Error> {
        let mut saving = files.save(Path::named(to.as_str())?).await?;
        let mut at = range.start;
        while at < range.end {
            if self.stop.is_stopped() {
                return Ok(End::Stopped);
            }
            let next = range.end.min(at + PIECE);
            saving.copy(file, at..next).await?;
            self.done += next - at;
            (self.each)(self.done);
            at = next;
        }
        saving.finish().await?;
        Ok(End::Whole)
    }
}

/// Gives a thing its new name with all its files, or leaves it as it was.
async fn carry(files: &mut Files<'_>, from: &str, to: &str, parts: &[&str]) -> Result<(), Error> {
    for (at, (old, new)) in family(from, parts).zip(family(to, parts)).enumerate() {
        let (Some(old), Some(new)) = (old, new) else { return Err(Error::BadName) };
        let error = match files.rename(Path::named(old.as_str())?, Path::named(new.as_str())?).await {
            Ok(()) => continue,
            Err(Error::NotFound) if at > 0 => continue,
            Err(error) => error,
        };
        for (old, new) in family(from, parts).zip(family(to, parts)).take(at) {
            let (Some(old), Some(new)) = (old, new) else { continue };
            let _ = files.rename(Path::named(new.as_str())?, Path::named(old.as_str())?).await;
        }
        return Err(error);
    }
    Ok(())
}

/// Puts a thing in another place, or gives it another name, with all its files. Nothing may have that name yet.
pub async fn move_to(files: &mut Files<'_>, from: &str, to: &str, parts: &[&str]) -> Result<(), Error> {
    files.stat(Path::named(from)?).await?;
    carry(files, from, to, parts).await
}

/// Puts all that is in a folder into another one that is there. What has a name that is taken there gets a number, and this
/// gives how many did. When it stops halfway, each thing is in one of the two folders.
pub async fn merge(files: &mut Files<'_>, from: &str, to: &str) -> Result<u32, Error> {
    let is_inside =
        |path: &str, of: &str| path.strip_prefix(of).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    if is_inside(to, from) || is_inside(from, to) && split(from).0 != to {
        return Err(Error::Inside);
    }
    let mut renamed = 0;
    let (mut here, mut there) = (Line::whole(from).ok_or(Error::BadName)?, Line::whole(to).ok_or(Error::BadName)?);
    loop {
        // What went is not there any more, so the next one is always the first.
        let (Some(found), _) = first(files, here.as_str(), oxiflipper_storage::Place::START).await? else {
            files.delete(Path::named(here.as_str())?).await?;
            if here.as_str() == from {
                return Ok(renamed);
            }
            here = Line::of(split(here.as_str()).0);
            there = Line::of(split(there.as_str()).0);
            continue;
        };
        if found.is_cut {
            return Err(Error::BadName);
        }
        let name = found.name.as_str();
        let old = join(here.as_str(), name).ok_or(Error::BadName)?;
        let new = join(there.as_str(), name).ok_or(Error::BadName)?;
        let taken: Option<Info> = match files.stat(Path::named(new.as_str())?).await {
            Ok(info) => Some(info),
            Err(Error::NotFound) => None,
            Err(error) => return Err(error),
        };
        if found.info.is_folder && taken.is_some_and(|other| other.is_folder) {
            (here, there) = (old, new);
            continue;
        }
        let new = match taken {
            Some(_) => {
                renamed += 1;
                find_free(files, there.as_str(), name, &[]).await?
            }
            None => new,
        };
        files.rename(Path::named(old.as_str())?, Path::named(new.as_str())?).await?;
    }
}

/// Takes the files out of a .tar archive into a new folder, which is there whole or not at all, and gives how many they
/// were. `each` hears how much of the archive is done, in bytes.
///
/// [`Error::Corrupt`] is for what is no archive, and [`Error::BadName`] for one with a name that the card cannot have, or
/// that leads out of the folder.
pub async fn unpack(
    files: &mut Files<'_>,
    archive: &str,
    to: &str,
    stop: &Stop,
    each: &mut dyn FnMut(u64),
) -> Result<(End, u32), Error> {
    sweep(files).await?;
    let half = join(HALF, split(to).1).ok_or(Error::BadName)?;
    let mut count = 0;
    let mut end = unpack_beside(files, archive, half.as_str(), stop, each, &mut count).await;
    if end == Ok(End::Whole) {
        end = carry(files, half.as_str(), to, &[]).await.map(|()| End::Whole);
    }
    Ok((tidy(files, end).await?, count))
}

async fn unpack_beside(
    files: &mut Files<'_>,
    archive: &str,
    half: &str,
    stop: &Stop,
    each: &mut dyn FnMut(u64),
    count: &mut u32,
) -> Result<End, Error> {
    let mut file = files.open(Path::named(archive)?).await?;
    make_way(files, half).await?;
    let mut at = 0;
    while let Some((member, next)) = tar::next(files, &mut file, at).await? {
        if !member.is_safe() {
            return Err(Error::BadName);
        }
        at = next;
        let name = member.name.as_str().trim_start_matches("./").trim_end_matches('/');
        if matches!(name, "" | ".") {
            continue;
        }
        let path = join(half, name).ok_or(Error::BadName)?;
        if member.is_folder {
            make_way(files, path.as_str()).await?;
            continue;
        }
        make_way(files, split(path.as_str()).0).await?;
        let mut job = Job { stop, each: &mut |done| each(member.at + done), done: 0 };
        let range = member.at..member.at + member.size;
        if job.copy_part(files, &mut file, range, &path).await? == End::Stopped {
            return Ok(End::Stopped);
        }
        *count += 1;
    }
    if at == 0 { Err(Error::Corrupt) } else { Ok(End::Whole) }
}

async fn sweep(files: &mut Files<'_>) -> Result<(), Error> {
    match clear(files, HALF, &mut |_| {}).await {
        Ok(()) | Err(Error::NotFound) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Takes away what is left of it. How it ended matters more than whether that worked.
async fn tidy(files: &mut Files<'_>, end: Result<End, Error>) -> Result<End, Error> {
    let _ = sweep(files).await;
    end
}

/// Whether a folder has something in it.
pub async fn has_something(files: &mut Files<'_>, folder: &str) -> Result<bool, Error> {
    let mut has = false;
    let each = files.list(Path::named(folder)?, oxiflipper_storage::Place::START, |_| {
        has = true;
        ControlFlow::Break(())
    });
    each.await?;
    Ok(has)
}
