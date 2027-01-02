// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::ops::ControlFlow;
use oxiflipper_stays::Stays;

use oxiflipper_design::{Line, free_name, is_same_name};
use oxiflipper_ports::{Files, Path, apart};
use oxiflipper_storage::{Error, Info, Place};

use crate::{copy::HALF, trash::FOLDER};

/// The path of something in a folder. There is none when it is longer than a path can be.
pub fn join(folder: &str, name: &str) -> Option<Line> {
    let mut path = Line::of(folder);
    (path.as_str().len() == folder.len() && path.push('/') && path.push_all(name)).then_some(path)
}

/// The folder that something is in, and its name there.
pub fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// Whether a path is this one, or of something in it. The card takes large and small letters for the same.
pub fn is_in(path: &str, folder: &str) -> bool {
    let mut names = path.split('/');
    folder.split('/').all(|folder| names.next().is_some_and(|name| is_same_name(name, folder)))
}

/// Whether two paths lead to the same thing.
pub fn is_same(one: &str, other: &str) -> bool {
    is_in(one, other) && is_in(other, one)
}

/// The files of one thing: this one, and then the others beside it whose names have the other ends. One whose path would
/// be too long is none.
pub fn family<'a>(path: &'a str, parts: &'a [&'a str]) -> impl Iterator<Item = Option<Line>> + 'a {
    let end = parts.iter().copied().find(|end| {
        let at = path.len().checked_sub(end.len());
        at.and_then(|at| path.get(at..)).is_some_and(|other| other.eq_ignore_ascii_case(end))
    });
    let others = parts.iter().copied().filter(move |other| end.is_some_and(|end| end != *other));
    let stem = &path[..path.len() - end.map_or(0, str::len)];
    let beside = others.map(move |other| {
        let whole = Line::from_format(format_args!("{stem}{other}"));
        (whole.as_str().len() == stem.len() + other.len()).then_some(whole)
    });
    core::iter::once_with(|| Line::whole(path)).chain(beside)
}

/// Whether something in the folder has this name, or that of another part of the same thing.
pub async fn is_taken(files: &mut Files<'_>, path: &str, parts: &[&str]) -> Result<bool, Error> {
    for path in family(path, parts) {
        let path = path.ok_or(Error::BadName)?;
        match files.stat(Path::named(path.as_str())?).await {
            Ok(_) => return Ok(true),
            Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

/// The path that a thing gets in this folder when it wants this name: the same, or with a number when it is taken.
pub async fn find_free(files: &mut Files<'_>, folder: &str, wanted: &str, parts: &[&str]) -> Result<Line, Error> {
    let mut taken = 0_u32;
    loop {
        let path = candidate(folder, wanted, taken)?;
        if !is_taken(files, path.as_str(), parts).await? {
            return Ok(path);
        }
        taken += 1;
    }
}

/// The path that it gets there when as many names before that are taken.
#[inline(never)]
pub(crate) fn candidate(folder: &str, wanted: &str, taken: u32) -> Result<Line, Error> {
    // The card cannot be asked in there, so it gives one candidate more each time.
    let left = Cell::new(taken);
    let is_known = |_: &str| left.replace(left.get().saturating_sub(1)) > 0;
    free_name(wanted, is_known).and_then(|name| join(folder, name.as_str())).ok_or(Error::BadName)
}

/// Makes a folder and those that it is in, as far as they are missing.
pub async fn make_way(files: &mut Files<'_>, folder: &str) -> Result<(), Error> {
    let card = folder.match_indices('/').nth(1).map_or(folder.len(), |(at, _)| at);
    let ends = folder.match_indices('/').map(|(at, _)| at).chain([folder.len()]).filter(|end| *end > card);
    for end in ends {
        match files.make_folder(Path::named(&folder[..end])?).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// What is in a folder.
pub struct First {
    pub name: Line,
    pub is_cut: bool,
    pub info: Info,
}

/// The first thing in a folder from this place on, and where it goes on after that.
pub(crate) async fn first(
    files: &mut Files<'_>,
    folder: &str,
    from: Place,
) -> Result<(Option<First>, Option<Place>), Error> {
    let mut found = None;
    let next = files.list(Path::named(folder)?, from, |listed| {
        if found.is_some() {
            return ControlFlow::Break(());
        }
        found = Some(First { name: Line::of(listed.name), is_cut: listed.is_cut, info: listed.info });
        ControlFlow::Continue(())
    });
    let next = next.await?;
    Ok((found, next))
}

/// What a [`Walk`] is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen {
    File(Info),
    /// What is in it comes next.
    Folder(Info),
    /// All that is in the folder was seen.
    Left,
    /// Its path is longer than one can be, so nothing opens it.
    TooLong(Info),
}

/// Goes through a folder and all that is in it, however deep it is. It keeps one path, so when it leaves a folder it looks
/// for its place in the one around it.
pub struct Walk {
    path: Line,
    /// How long the path is where it began.
    root: usize,
    next: Next,
}

enum Next {
    /// The path is a folder, and it goes on there.
    In(Place),
    /// The path is a file, in a folder with a path this long.
    After(usize, Option<Place>),
    /// The path is a folder that is over.
    Out,
    Over,
}

impl Walk {
    pub fn new(folder: Line) -> Self {
        Self { root: folder.as_str().len(), path: folder, next: Next::In(Place::START) }
    }

    /// Of what was seen last. For [`Seen::TooLong`] it is the folder.
    pub fn path(&self) -> &str {
        self.path.as_str()
    }

    /// Goes past what is in the folder that was just seen.
    pub fn skip(&mut self) {
        if matches!(self.next, Next::In(_)) {
            self.next = Next::Out;
        }
    }

    /// When a folder cannot be read, that is what [`path`](Self::path) is, and who can do without it goes on after it.
    pub async fn next(&mut self, files: &mut Files<'_>) -> Result<Option<Seen>, Error> {
        // Each crate that waits for an async function gets its code once more, but what waits `apart` in here is there once.
        apart(|| self.find_next(files)).await
    }

    async fn find_next(&mut self, files: &mut Files<'_>) -> Result<Option<Seen>, Error> {
        let from = match core::mem::replace(&mut self.next, Next::Over) {
            Next::Over => return Ok(None),
            Next::In(place) => Some(place),
            Next::After(length, place) => {
                self.path = Line::of(&self.path.as_str()[..length]);
                place
            }
            Next::Out if self.path.as_str().len() == self.root => return Ok(None),
            Next::Out => {
                let (folder, name) = split(self.path.as_str());
                let (folder, name) = (Line::of(folder), Line::of(name));
                self.path = folder;
                self.next = Next::Out;
                let mut is_past = false;
                let place = files.list(Path::named(self.path.as_str())?, Place::START, |listed| {
                    if is_past {
                        return ControlFlow::Break(());
                    }
                    is_past = listed.name == name.as_str();
                    ControlFlow::Continue(())
                });
                place.await?
            }
        };
        self.next = Next::Out;
        let found = match from {
            Some(place) => first(files, self.path.as_str(), place).await?,
            None => (None, None),
        };
        let (Some(First { name, is_cut, info }), next) = found else {
            return Ok(Some(Seen::Left));
        };
        let length = self.path.as_str().len();
        let Some(path) = join(self.path.as_str(), name.as_str()).filter(|_| !is_cut) else {
            self.next = Next::After(length, next);
            return Ok(Some(Seen::TooLong(info)));
        };
        self.path = path;
        if info.is_folder {
            self.next = Next::In(Place::START);
            return Ok(Some(Seen::Folder(info)));
        }
        self.next = Next::After(length, next);
        Ok(Some(Seen::File(info)))
    }
}

/// Whether it is a folder that the device keeps on the card for itself, and that nobody means who means the whole card.
pub(crate) fn is_ours(folder: &str) -> bool {
    [HALF, FOLDER].contains(&folder)
}

/// How much something is, with all that is in it. A folder does not count itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Measured {
    pub bytes: u64,
    pub files: u32,
    pub folders: u32,
}

/// `each` hears how much there was until now.
pub async fn measure(files: &mut Files<'_>, path: &str, each: &mut dyn FnMut(&Measured)) -> Result<Measured, Error> {
    let mut all = Measured::default();
    let at = Path::named(path)?;
    if !at.rest().is_empty() {
        let info = files.stat(at).await?;
        if !info.is_folder {
            return Ok(Measured { bytes: info.size, files: 1, folders: 0 });
        }
    }
    let mut walk = Walk::new(Line::whole(path).ok_or(Error::BadName)?);
    while let Some(seen) = walk.next(files).await? {
        let (Seen::File(info) | Seen::Folder(info) | Seen::TooLong(info)) = seen else { continue };
        if matches!(seen, Seen::Folder(_)) && is_ours(walk.path()) {
            walk.skip();
        } else if info.is_folder {
            all.folders += 1;
        } else {
            all.bytes = all.bytes.saturating_add(info.size);
            all.files += 1;
        }
        each(&all);
    }
    Ok(all)
}

/// Deletes a file, or a folder with all that is in it, for good. When this is dropped, what is left is in its place.
///
/// `gone` hears how many files and folders are gone by now.
pub async fn clear(files: &mut Files<'_>, path: &str, gone: &mut dyn FnMut(u32)) -> Result<(), Error> {
    // As in [`Walk::next`].
    apart(|| clear_all(files, path, gone)).await
}

async fn clear_all(files: &mut Files<'_>, path: &str, gone: &mut dyn FnMut(u32)) -> Result<(), Error> {
    if !files.stat(Path::named(path)?).await?.is_folder {
        files.delete(Path::named(path)?).await?;
        gone(1);
        return Ok(());
    }
    let mut folder = Line::whole(path).ok_or(Error::BadName)?;
    // To delete a file moves none of the others, so it goes on from where it was, and looks once more from the start
    // before the folder goes.
    let mut from = Place::START;
    let mut count = 0;
    loop {
        let (found, next) = first(files, folder.as_str(), from).await?;
        let was = core::mem::replace(&mut from, next.unwrap_or(Place::START));
        let Some(First { name, is_cut, info }) = found else {
            if was != Place::START {
                continue;
            }
            files.delete(Path::named(folder.as_str())?).await?;
            count += 1;
            gone(count);
            if folder.as_str() == path {
                return Ok(());
            }
            folder = Line::of(split(folder.as_str()).0);
            continue;
        };
        match join(folder.as_str(), name.as_str()) {
            _ if is_cut => return Err(Error::BadName),
            Some(inside) if info.is_folder => {
                folder = inside;
                from = Place::START;
            }
            Some(inside) => {
                files.delete(Path::named(inside.as_str())?).await?;
                count += 1;
                gone(count);
            }
            None if folder.as_str() == path => return Err(Error::BadName),
            // What got here from a place with a shorter path is within reach again closer to the start.
            None => {
                let mut number = 0_u32;
                folder = loop {
                    number += 1;
                    let near = Line::from_format(format_args!("{path}/{number}"));
                    match files.rename(Path::named(folder.as_str())?, Path::named(near.as_str())?).await {
                        Ok(()) => break near,
                        Err(Error::Exists) => {}
                        Err(error) => return Err(error),
                    }
                };
                from = Place::START;
            }
        }
    }
}
