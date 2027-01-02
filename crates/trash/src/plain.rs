// SPDX-License-Identifier: GPL-3.0-only

//! What is done to a folder with all that is in it, and how a thing gets in the trash, as plain code. It is for
//! code that comes from the card when it is wanted, where each byte takes memory. The trash is the same one, so what is in
//! here knows its folder and its records from the other half of this crate.

use core::ops::ControlFlow;

use oxiflipper_design::Line;
use oxiflipper_ports::{Missed, Path, PlainFiles, PlainSaving, but};
use oxiflipper_storage::{Error, Info, Place, Stamp};

use crate::copy::{HALF, KEPT, PIECE};
use crate::folders::{Seen, candidate, is_in, is_ours, join, split};
use crate::trash::{Entry, FOLDER, MOST, Who};

/// What goes to the trash.
#[derive(Clone, Copy)]
pub struct Gone<'a> {
    pub path: &'a str,
    /// A file or a folder from another place that goes with it, such as the files that a mod keeps.
    pub with: Option<&'a str>,
    pub who: &'a Who,
    pub when: Stamp,
    /// With all that is in it, and in what goes with it.
    pub bytes: u64,
}

/// Makes a folder and those that it is in, as far as they are missing.
#[inline(never)]
pub fn make_way(files: PlainFiles<'_>, folder: &str) -> Result<(), Missed> {
    let card = folder.match_indices('/').nth(1).map_or(folder.len(), |(at, _)| at);
    let ends = folder.match_indices('/').map(|(at, _)| at).chain([folder.len()]).filter(|end| *end > card);
    for end in ends {
        files.make_folder(Path::named(folder.get(..end).unwrap_or_default())?).or_else(but(Error::Exists))?;
    }
    Ok(())
}

/// What [`first_inside`] found.
#[derive(Clone, Copy)]
pub struct Inside {
    pub info: Info,
    pub is_cut: bool,
    /// Its path is as short as one has to be, and it is there.
    pub fits: bool,
}

/// The first thing in a folder from this place on, with its path in `inside`, and where it goes on after that. Two paths are
/// large, so there are no others while a folder is gone through.
pub fn first_inside(
    files: PlainFiles<'_>,
    folder: &Line,
    from: Place,
    inside: &mut Line,
) -> Result<(Option<Inside>, Option<Place>), Missed> {
    let mut found = None;
    let next = files.list(Path::named(folder.as_str())?, from, &mut |listed| {
        if found.is_some() {
            return ControlFlow::Break(());
        }
        inside.clone_from(folder);
        let fits = inside.push('/') && inside.push_all(listed.name);
        found = Some(Inside { info: listed.info, is_cut: listed.is_cut, fits });
        ControlFlow::Continue(())
    })?;
    Ok((found, next))
}

/// Shows all that is in a folder to `each`, with its path. It keeps one path, so when it leaves a folder it looks for its
/// place in the one around it. What the device keeps for itself is not shown.
pub fn walk(
    files: PlainFiles<'_>,
    folder: &str,
    each: &mut dyn FnMut(Seen, &str) -> Result<(), Missed>,
) -> Result<(), Missed> {
    let mut path = Line::whole(folder).ok_or(Error::BadName)?;
    let mut inside = path.clone();
    let mut from = Some(Place::START);
    loop {
        let (found, next) = match from {
            Some(place) => first_inside(files, &path, place, &mut inside)?,
            None => (None, None),
        };
        from = next;
        if let Some(Inside { info, is_cut, fits }) = found {
            if is_cut || !fits {
                each(Seen::TooLong(info), path.as_str())?;
            } else if is_ours(inside.as_str()) {
                // The device's own.
            } else if info.is_folder {
                each(Seen::Folder(info), inside.as_str())?;
                path.clone_from(&inside);
                from = Some(Place::START);
            } else {
                each(Seen::File(info), inside.as_str())?;
            }
            continue;
        }
        if path.as_str() == folder {
            return Ok(());
        }
        let (around, name) = split(path.as_str());
        let mut is_past = false;
        from = files.list(Path::named(around)?, Place::START, &mut |listed| {
            if is_past {
                return ControlFlow::Break(());
            }
            is_past = listed.name == name;
            ControlFlow::Continue(())
        })?;
        path = Line::of(around);
    }
}

/// How many bytes are in a folder.
pub fn weigh(files: PlainFiles<'_>, folder: &str) -> Result<u64, Missed> {
    let mut bytes = 0_u64;
    walk(files, folder, &mut |seen, _| {
        if let Seen::File(info) | Seen::TooLong(info) = seen {
            bytes = bytes.saturating_add(info.size);
        }
        Ok(())
    })?;
    Ok(bytes)
}

/// Says in `path` which one a thing gets in this folder when it wants this name: the same, or with a number when it is taken.
#[inline(never)]
pub fn find_free(files: PlainFiles<'_>, folder: &str, wanted: &str, path: &mut Line) -> Result<(), Missed> {
    let mut taken = 0;
    loop {
        *path = candidate(folder, wanted, taken)?;
        if files.find(Path::named(path.as_str())?)?.is_none() {
            return Ok(());
        }
        taken += 1;
    }
}

/// Deletes a file, or a folder with all that is in it, for good. That there is none is no error.
pub fn clear(files: PlainFiles<'_>, path: &str) -> Result<(), Missed> {
    match files.find(Path::named(path)?)? {
        None => return Ok(()),
        Some(info) if !info.is_folder => return files.delete(Path::named(path)?),
        Some(_) => {}
    }
    let mut folder = Line::whole(path).ok_or(Error::BadName)?;
    let mut inside = folder.clone();
    // To delete a file moves none of the others, so it goes on from where it was, and looks once more from the start
    // before the folder goes.
    let mut from = Place::START;
    loop {
        let (found, next) = first_inside(files, &folder, from, &mut inside)?;
        let was = core::mem::replace(&mut from, next.unwrap_or(Place::START));
        let Some(Inside { info, is_cut, fits }) = found else {
            if was != Place::START {
                continue;
            }
            files.delete(Path::named(folder.as_str())?)?;
            if folder.as_str() == path {
                return Ok(());
            }
            folder = Line::of(split(folder.as_str()).0);
            continue;
        };
        if is_cut || (!fits && folder.as_str() == path) {
            return Err(Error::BadName.into());
        }
        if fits && !info.is_folder {
            files.delete(Path::named(inside.as_str())?)?;
            continue;
        }
        if !fits {
            // What got here from a place with a shorter path is within reach again closer to the start.
            bring_near(files, folder.as_str(), path, &mut inside)?;
        }
        folder.clone_from(&inside);
        from = Place::START;
    }
}

/// Moves a folder right into this one, under a number that nothing has there, and says where it is now.
fn bring_near(files: PlainFiles<'_>, old: &str, folder: &str, near: &mut Line) -> Result<(), Missed> {
    for number in 1.. {
        *near = Line::of(folder);
        if !(near.push('/') && near.push_number(number)) {
            break;
        }
        match files.rename(Path::named(old)?, Path::named(near.as_str())?) {
            Err(Missed::Card(Error::Exists)) => {}
            end => return end,
        }
    }
    Err(Error::BadName.into())
}

/// The files that something is copied from, and those that it goes to.
#[derive(Clone, Copy)]
pub struct Ways<'f> {
    pub from: PlainFiles<'f>,
    pub to: PlainFiles<'f>,
    /// Both are on one card.
    pub is_one: bool,
}

/// Copies a file, or a folder with all that is in it, to a name that nothing has. It is there whole, or not at all: until
/// then it is where the other half of this crate has its [`HALF`], and what was left of one there is cleared first.
pub fn copy(ways: Ways<'_>, old: &str, new: &str, is_folder: bool) -> Result<(), Missed> {
    clear(ways.to, HALF)?;
    let done = copy_beside(ways, old, new, is_folder);
    // Why it did not work is what the script has to know.
    if done != Err(Missed::Stopped) {
        _ = clear(ways.to, HALF);
    }
    done
}

fn copy_beside(ways: Ways<'_>, old: &str, new: &str, is_folder: bool) -> Result<(), Missed> {
    let half = join(HALF, split(new).1).ok_or(Error::BadName)?;
    make_way(ways.to, if is_folder { half.as_str() } else { HALF })?;
    if is_folder {
        walk(ways.from, old, &mut |seen, path| {
            let rest = path.get(old.len() + 1..).unwrap_or_default();
            let half = join(half.as_str(), rest).ok_or(Error::BadName)?;
            match seen {
                Seen::Folder(_) => ways.to.make_folder(Path::named(half.as_str())?),
                Seen::File(_) => copy_file(ways, path, half.as_str()),
                Seen::TooLong(_) | Seen::Left => Err(Error::BadName.into()),
            }
        })?;
    } else {
        copy_file(ways, old, half.as_str())?;
    }
    ways.to.rename(Path::named(half.as_str())?, Path::named(new)?)
}

fn copy_file(Ways { from, to, is_one }: Ways<'_>, old: &str, new: &str) -> Result<(), Missed> {
    let (old, new) = (&mut from.open(Path::named(old)?)?, Path::named(new)?);
    let size = old.size();
    if is_one {
        return to.save(new, &mut |saving| {
            let mut at = 0;
            while at < size {
                let next = size.min(at + PIECE);
                saving.copy(old, at..next)?;
                at = next;
                if at < size && at.is_multiple_of(KEPT) {
                    saving.keep()?;
                }
            }
            Ok(())
        });
    }
    // The blocks of an image are in a file of the card, and whoever saves has the card for itself until that is over.
    let mut new = to.create(new)?;
    let (mut at, mut bytes) = (0, [0; 256]);
    while at < size {
        let count = from.read(old, at, &mut bytes)?;
        if count == 0 {
            return Err(Error::Corrupt.into());
        }
        to.write(&mut new, at, &bytes[..count])?;
        at += count as u64;
    }
    Ok(())
}

/// Shows what is in the trash, in no order.
fn scan(files: PlainFiles<'_>, each: &mut dyn FnMut(Entry)) -> Result<(), Missed> {
    let end = files.list(Path::named(FOLDER)?, Place::START, &mut |listed| {
        Entry::of(listed.name, listed.info.is_folder).filter(|_| !listed.is_cut).into_iter().for_each(&mut *each);
        ControlFlow::Continue(())
    });
    // Nothing was ever deleted on this card.
    end.map(drop).or_else(but(Error::NotFound))
}

/// As [`put`](crate::put), for a thing that has no other files beside it.
pub fn put(files: PlainFiles<'_>, gone: Gone<'_>, room: u64) -> Result<u32, Missed> {
    for path in [Some(gone.path), gone.with].into_iter().flatten() {
        if is_in(path, FOLDER) || Path::named(path)?.rest().is_empty() {
            return Err(Error::Protected.into());
        }
    }
    if gone.bytes > room {
        return Err(Error::TooLarge.into());
    }
    let mut last = 0;
    scan(files, &mut |entry| last = last.max(entry.id()))?;
    let id = last.checked_add(1).ok_or(Error::FolderFull)?;
    make_way(files, FOLDER)?;
    // The record goes first. One whose thing never came is swept away.
    let (record, place) = (Entry::Record { id, bytes: gone.bytes }.path(), Entry::Thing(id).path());
    let (record, folder) = (Path::named(record.as_str())?, Path::named(place.as_str())?);
    files.save(record, &mut |saving| write(saving, &gone))?;
    if let Err(missed) = carry(files, &gone, folder, place.as_str()) {
        _ = files.delete(folder);
        _ = files.delete(record);
        return Err(missed);
    }
    // It is in the trash, so what goes wrong from here on is for the next one to do again.
    _ = trim(files, room, id);
    Ok(id)
}

/// Takes it there with what goes with it, or nothing.
#[inline(never)]
fn carry(files: PlainFiles<'_>, gone: &Gone<'_>, folder: Path<'_>, place: &str) -> Result<(), Missed> {
    let inside = |from: &str| join(place, split(from).1).ok_or(Error::BadName);
    files.make_folder(folder)?;
    let to = inside(gone.path)?;
    files.rename(Path::named(gone.path)?, Path::named(to.as_str())?)?;
    let Some(with) = gone.with else { return Ok(()) };
    let done =
        inside(with).map_err(Missed::from).and_then(|to| files.rename(Path::named(with)?, Path::named(to.as_str())?));
    done.or_else(but(Error::NotFound)).inspect_err(|_| {
        _ = Path::named(to.as_str()).map(|to| files.rename(to, Path::named(gone.path)?));
    })
}

/// The record, as the other half of this crate writes it.
#[inline(never)]
fn write(saving: &mut PlainSaving<'_>, gone: &Gone<'_>) -> Result<(), Missed> {
    let (folder, name) = split(gone.path);
    let Stamp { year, month, day, hour, minute, second } = gone.when;
    let mut when = Line::default();
    for number in [year.into(), month.into(), day.into(), hour.into(), minute.into(), second.into()] {
        _ = (when.as_str().is_empty() || when.push(' ')) && when.push_number(number);
    }
    let (by, who) = match gone.who {
        Who::Person => ("person", ""),
        Who::Program(name) => ("program", name.as_str()),
        Who::Unknown => ("", ""),
    };
    let with = gone.with.map(|path| ("With: ", path));
    for (key, value) in [
        ("Filetype: ", "Oxiflipper trash"),
        ("Version: ", "1"),
        ("Name: ", name),
        ("Was in: ", folder),
        ("Deleted: ", when.as_str()),
        ("By: ", by),
        ("Who: ", who),
        ("Parts: ", ""),
    ]
    .into_iter()
    .chain(with)
    {
        for piece in [key, value, "\n"] {
            saving.write(piece.as_bytes())?;
        }
    }
    Ok(())
}

/// Sees to it that the trash has no more than it may, and lets the oldest things go for that.
#[inline(never)]
fn trim(files: PlainFiles<'_>, room: u64, newest: u32) -> Result<(), Missed> {
    // A record without its thing takes no room, so nothing real goes for it: those go first.
    for is_real in [false, true] {
        let mut after = 0;
        loop {
            let (mut things, mut bytes, mut oldest) = (0, 0_u64, None);
            scan(files, &mut |entry| {
                match entry {
                    Entry::Thing(_) => things += 1,
                    Entry::Record { bytes: more, .. } => bytes = bytes.saturating_add(more),
                }
                if entry.id() > after && oldest.is_none_or(|(id, _)| entry.id() <= id) {
                    // The record is what says how much it has.
                    let record = oldest.filter(|(id, _)| *id == entry.id()).and_then(|(_, record)| record);
                    oldest = Some((entry.id(), if let Entry::Record { .. } = entry { Some(entry) } else { record }));
                }
            })?;
            let Some((id, record)) = oldest.filter(|(id, _)| *id != newest) else { break };
            if things <= MOST && bytes <= room {
                return Ok(());
            }
            after = id;
            let thing = Entry::Thing(id).path();
            if is_real || files.find(Path::named(thing.as_str())?)?.is_none() {
                let done = clear(files, thing.as_str())
                    .and_then(|()| record.map_or(Ok(()), |record| files.delete(Path::named(record.path().as_str())?)));
                // One that stays does not keep the others.
                if let Err(missed @ (Missed::Stopped | Missed::Card(Error::Gone))) = done {
                    return Err(missed);
                }
            }
        }
    }
    Ok(())
}
