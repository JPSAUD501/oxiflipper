// SPDX-License-Identifier: GPL-3.0-only

//! What takes more than one call of [`Files`]. Each is a value that does a piece at a time, one for each
//! [`App::wake`](crate::App::wake), so the person sees how far it is and stops it whenever they want.

use core::cell::{Cell, RefCell};

use oxiflipper_design::{Line, free_name, inside};
use oxiflipper_storage::is_draft;

use crate::{Entry, Files, Trouble};

/// A path has no room for many more folders in each other than this.
const DEEPEST: usize = 32;
/// The folder has nothing more. No place is like this.
const ENDED: u32 = u32::MAX;
/// How much is copied in one piece, in bytes.
const PIECE: u32 = 8 * 1024;
const TOP: &str = "/ext";
/// Where the folder of every app is.
const APPS: &str = "/ext/apps_data";
const DRAFT: &str = ".oxiflip-copy.part";
const _: () = assert!(is_draft(DRAFT));

/// The file or the folder with this name in this folder, as [`Files`] takes it. The folder of the app is "". One that is
/// too long is refused.
pub fn path_in(folder: &str, name: &str) -> Result<Line, Trouble> {
    let mut path = Line::whole(folder).ok_or(Trouble::BadName)?;
    let has_room = (folder.is_empty() || path.push('/')) && name.chars().all(|letter| path.push(letter));
    if has_room { Ok(path) } else { Err(Trouble::BadName) }
}

/// The path for a new file in this folder, when nobody is asked for its name: this name, or the same with a number when
/// it is taken, as in [`free_name`].
pub fn free_file(files: &mut dyn Files, folder: &str, name: &str) -> Result<Line, Trouble> {
    let (files, trouble) = (RefCell::new(files), Cell::new(None));
    let free = free_name(name, |name| {
        let taken = path_in(folder, name).and_then(|path| is_taken(&mut **files.borrow_mut(), path.as_str()));
        taken.unwrap_or_else(|wrong| {
            trouble.set(Some(wrong));
            false
        })
    });
    match trouble.get() {
        Some(trouble) => Err(trouble),
        None => path_in(folder, free.ok_or(Trouble::BadName)?.as_str()),
    }
}

fn is_taken(files: &mut dyn Files, path: &str) -> Result<bool, Trouble> {
    match files.size(path) {
        Ok(_) => Ok(true),
        Err(Trouble::Gone) => Ok(false),
        // A folder has no size.
        Err(_) if is_folder(files, path) => Ok(true),
        Err(trouble) => Err(trouble),
    }
}

fn is_folder(files: &mut dyn Files, path: &str) -> bool {
    files.list(path, &mut |_| false).is_ok()
}

/// The folder that this is in, which is "" for what is right in the folder of the app.
pub(crate) fn above(path: &str) -> Line {
    Line::of(path.rsplit_once('/').map_or("", |(above, _)| above))
}

/// Looks through a folder and the folders in it, a few things at a time.
#[derive(Clone, Debug)]
pub struct Walk {
    /// Where it is now.
    folder: Line,
    /// How each folder on the way to it goes on, and it as the last.
    places: [u32; DEEPEST],
    depth: usize,
    is_over: bool,
}

impl Walk {
    pub fn new(folder: &str) -> Result<Self, Trouble> {
        let folder = Line::whole(folder).ok_or(Trouble::BadName)?;
        Ok(Self { folder, places: [0; _], depth: 0, is_over: false })
    }

    /// Gives up to `most` things to `each`, with the folder that each is in, and says whether there may be more. For a
    /// folder, `each` says whether the walk goes into it: right then, before what comes after it.
    ///
    /// When the path of that folder is too long it is [`Trouble::BadName`], and the next call goes on after it. After any
    /// other trouble, the next call begins with the same things again.
    pub fn step(
        &mut self,
        files: &mut dyn Files,
        most: usize,
        each: &mut dyn FnMut(&str, Entry<'_>) -> bool,
    ) -> Result<bool, Trouble> {
        if self.is_over {
            return Ok(false);
        }
        let (folder, mut left) = (self.folder.as_str(), most.max(1));
        let (mut next, mut into) = (ENDED, None);
        files.list_from(folder, self.places[self.depth], &mut |entry| {
            if left == 0 || into.is_some() {
                next = entry.place;
                return false;
            }
            left -= 1;
            if each(folder, entry) && entry.is_folder {
                into = Some(path_in(folder, entry.name));
            }
            true
        })?;
        self.places[self.depth] = next;
        let is_too_long = into.is_some();
        if let Some(Ok(into)) = into
            && let Some(place) = self.places.get_mut(self.depth + 1)
        {
            *place = 0;
            (self.folder, self.depth) = (into, self.depth + 1);
            return Ok(true);
        }
        while self.places[self.depth] == ENDED && !self.is_over {
            if self.depth == 0 {
                self.is_over = true;
            } else {
                (self.folder, self.depth) = (above(self.folder.as_str()), self.depth - 1);
            }
        }
        if is_too_long { Err(Trouble::BadName) } else { Ok(!self.is_over) }
    }
}

/// Deletes a file, or a folder with all that is in it. Dropping it is how to stop: the rest stays.
#[derive(Clone, Debug)]
pub struct Erasing {
    top: Line,
    folder: Line,
    /// Before this there is nothing left in the folder, as far as it knows.
    from: u32,
    count: u32,
    is_over: bool,
}

impl Erasing {
    /// The card itself is refused, and so is the folder of the app, which it calls "".
    pub fn new(name: &str) -> Result<Self, Trouble> {
        let top = Line::whole(name.trim_end_matches('/')).ok_or(Trouble::BadName)?;
        let is_too_much = top.as_str().is_empty() || inside(TOP, top.as_str()).is_some();
        if is_too_much {
            Err(Trouble::BadName)
        } else {
            Ok(Self { folder: top.clone(), top, from: 0, count: 0, is_over: false })
        }
    }

    /// Deletes the next thing, and says whether there may be more. After a trouble, another call tries the same again.
    pub fn step(&mut self, files: &mut dyn Files) -> Result<bool, Trouble> {
        if self.is_over {
            return Ok(false);
        }
        let mut found = None;
        let folder = self.folder.as_str();
        let listed = files.list_from(folder, self.from, &mut |entry| {
            found = Some((path_in(folder, entry.name), entry.is_folder, entry.place));
            false
        });
        let is_top = folder == self.top.as_str();
        match (listed, found) {
            // It is a file, or it says itself what is wrong.
            (Err(_), _) if is_top && self.count == 0 => {
                files.delete(folder)?;
                (self.count, self.is_over) = (1, true);
                Ok(false)
            }
            (Err(trouble), _) => Err(trouble),
            (Ok(()), Some((path, true, _))) => {
                (self.folder, self.from) = (path?, 0);
                Ok(true)
            }
            (Ok(()), Some((path, false, place))) => {
                files.delete(path?.as_str())?;
                // From here on, and not from the start, because a long folder has a long way to what is left of it.
                self.from = place;
                self.count += 1;
                Ok(true)
            }
            // What was deleted may have moved something to before that place.
            (Ok(()), None) if self.from > 0 => {
                self.from = 0;
                Ok(true)
            }
            (Ok(()), None) => {
                files.delete(folder)?;
                self.count += 1;
                (self.folder, self.is_over) = (above(folder), is_top);
                Ok(!is_top)
            }
        }
    }

    /// How many files and folders are gone.
    pub const fn count(&self) -> u32 {
        self.count
    }
}

/// Copies a file, or a folder with all that is in it. Nothing is lost by it: what is there stays, and a file whose name
/// is taken gets a number, as in [`free_file`]. A folder that is there gets the copies beside what it has.
///
/// Until a file is whole it is a hidden one in the folder of the app, so none that looks whole is not. When nobody goes on
/// with that one, because the power went, the device deletes it.
#[derive(Clone, Debug)]
pub struct Copying {
    from: Line,
    to: Line,
    walk: Walk,
    at: At,
    count: u32,
    bytes: u64,
}

#[derive(Clone, Debug)]
#[expect(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
enum At {
    Start,
    Between,
    /// This is next, from the first path to the second.
    Next {
        from: Line,
        to: Line,
        is_folder: bool,
    },
    Copies {
        from: Line,
        to: Line,
        draft: Line,
        /// How much of it is there.
        done: u32,
    },
    End,
}

impl Copying {
    /// `to` is what the copy is called, and not the folder that it goes into. The folder of the app is "".
    pub fn new(from: &str, to: &str) -> Result<Self, Trouble> {
        let whole = |path: &str| Line::whole(path.trim_end_matches('/')).ok_or(Trouble::BadName);
        let (from, to) = (whole(from)?, whole(to)?);
        Ok(Self { walk: Walk::new(from.as_str())?, from, to, at: At::Start, count: 0, bytes: 0 })
    }

    /// Does the next piece, and says whether there may be more. A folder that would be copied into itself is
    /// [`Trouble::BadName`].
    ///
    /// When a path in the folder is too long it is [`Trouble::BadName`] too, and the next call goes on after it. After any
    /// other trouble, the next call tries the same again, so a person who made room goes on where it was.
    pub fn step(&mut self, files: &mut dyn Files) -> Result<bool, Trouble> {
        match &mut self.at {
            At::Start => {
                let is_folder = is_folder(files, self.from.as_str());
                if is_folder && leads_into(self.to.as_str(), self.from.as_str()) {
                    return Err(Trouble::BadName);
                }
                self.at = At::Next { from: self.from.clone(), to: self.to.clone(), is_folder };
            }
            At::Between => {
                let mut found = None;
                let has_more = self.walk.step(files, 1, &mut |folder, entry| {
                    found = Some((path_in(folder, entry.name), entry.is_folder));
                    true
                })?;
                let Some((from, is_folder)) = found else {
                    if !has_more {
                        self.at = At::End;
                    }
                    return Ok(has_more);
                };
                let from = from?;
                let rest = inside(from.as_str(), self.from.as_str()).ok_or(Trouble::BadName)?;
                self.at = At::Next { to: path_in(self.to.as_str(), rest)?, from, is_folder };
            }
            At::Next { to, is_folder: true, .. } => {
                files.make_folder(to.as_str())?;
                self.at = At::Between;
            }
            At::Next { from, to, is_folder: false } => {
                let folder = above(to.as_str());
                let name = to.as_str().rsplit('/').next().unwrap_or_default();
                let to = free_file(files, folder.as_str(), name)?;
                let draft = free_file(files, "", DRAFT)?;
                files.add(draft.as_str(), &[])?;
                self.at = At::Copies { from: from.clone(), to, draft, done: 0 };
            }
            At::Copies { from, to, draft, done } => {
                // After a trouble there may be more in it. And without it the rest would look like all of the file.
                files.shorten(draft.as_str(), *done)?;
                let count = files.add_from(draft.as_str(), from.as_str(), *done, PIECE)?;
                *done += count;
                self.bytes += u64::from(count);
                if count == PIECE {
                    return Ok(true);
                }
                files.rename(draft.as_str(), to.as_str())?;
                self.count += 1;
                // Only a folder has more than itself.
                let is_all = from == &self.from;
                self.at = if is_all { At::End } else { At::Between };
                return Ok(!is_all);
            }
            At::End => return Ok(false),
        }
        Ok(true)
    }

    /// What is copied right now, for the person to see. None is between two of them.
    pub fn now(&self) -> Option<&Line> {
        match &self.at {
            At::Next { from, .. } | At::Copies { from, .. } => Some(from),
            _ => None,
        }
    }

    /// How many files are copied.
    pub const fn count(&self) -> u32 {
        self.count
    }

    /// How many bytes are copied. How many there will be a [`Walk`] says before.
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Takes away the file that is not whole. The copies that are stay.
    pub fn stop(self, files: &mut dyn Files) -> Result<(), Trouble> {
        match self.at {
            At::Copies { draft, .. } => files.delete(draft.as_str()),
            _ => Ok(()),
        }
    }
}

/// Whether a path is that of this folder or of something in it. An app knows its own folder by two names, and only one of
/// them says where on the card it is. So whatever could be the same is.
fn leads_into(to: &str, from: &str) -> bool {
    fn own(path: &str) -> Option<&str> {
        inside(path, APPS).map(|rest| rest.split_once('/').map_or("", |(_, own)| own))
    }
    match (to.starts_with('/'), from.starts_with('/')) {
        (true, false) => own(to).is_some_and(|to| inside(to, from).is_some()),
        (false, true) => inside(APPS, from).is_some() || own(from).is_some_and(|from| inside(to, from).is_some()),
        _ => inside(to, from).is_some(),
    }
}
