// SPDX-License-Identifier: GPL-3.0-only

//! What is done with a folder and all that is in it, one entry at a time.

use core::mem;

use oxiflipper_storage::{Blocks, Error, File, Info, Place, plain::Volume};

use crate::{
    Failure, Path,
    part::{self, Part},
};

/// How many folders can be in one another.
const DEEPEST: usize = 32;

/// Goes through all that is in a folder. Each folder comes before what is in it.
pub struct Walk {
    /// Where each folder goes on, from the outer one to the one that this is in.
    places: [Option<Place>; DEEPEST],
    depth: usize,
    /// What the path leads to, if that is not a folder that this is in.
    here: Option<Here>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Here {
    File,
    Folder,
}

impl Walk {
    pub const fn new() -> Self {
        let mut places = [None; DEEPEST];
        places[0] = Some(Place::START);
        Self { places, depth: 0, here: None }
    }

    /// Leads the path, which is at the folder at first, to the next one. In the end it is back at the folder.
    pub fn next<B: Blocks>(&mut self, files: &mut Volume<B>, path: &mut Path) -> Result<Option<Info>, Failure> {
        match self.here.take() {
            Some(Here::File) => path.pop(),
            Some(Here::Folder) => {
                self.depth += 1;
                *self.places.get_mut(self.depth).ok_or(Failure::BadName)? = Some(Place::START);
            }
            None => {}
        }
        loop {
            if let Some(place) = self.places[self.depth]
                && let Some((info, next)) = path.enter(files, place)?
            {
                self.places[self.depth] = next;
                self.here = Some(if info.is_folder { Here::Folder } else { Here::File });
                return Ok(Some(info));
            }
            self.places[self.depth] = None;
            if self.depth == 0 {
                return Ok(None);
            }
            self.depth -= 1;
            path.pop();
        }
    }
}

/// Deletes something with all that is in it. True once there is nothing left. The path leads to what goes next.
pub(crate) struct Remove {
    start: usize,
    /// Without it a folder has to be empty.
    is_recursive: bool,
    /// What the path leads to is not deleted for sure. The call that does it did not come back yet, was dropped, or did
    /// only a part.
    is_deleting: bool,
}

impl Remove {
    pub fn new(path: &Path, is_recursive: bool) -> Result<Self, Failure> {
        if path.is_root() {
            return Err(Failure::BadName);
        }
        Ok(Self { start: path.len(), is_recursive, is_deleting: false })
    }

    pub fn step<B: Blocks>(&mut self, files: &mut Volume<B>, path: &mut Path) -> Result<bool, Failure> {
        let was_dropped = mem::replace(&mut self.is_deleting, true);
        let result = part::delete(files, path);
        self.is_deleting = result == Ok(false);
        match result {
            Ok(false) => {}
            Ok(true) | Err(Error::NotFound) if path.len() == self.start => return Ok(true),
            Ok(true) => path.pop(),
            // The call that was dropped deleted it. If none was, the card lists a name by which it cannot be found, and it
            // would be the next one again and again.
            Err(Error::NotFound) if was_dropped => path.pop(),
            Err(Error::NotEmpty) if self.is_recursive => {
                path.enter(files, Place::START)?.ok_or(Failure::Internal)?;
            }
            Err(error) => return Err(error.into()),
        }
        Ok(false)
    }
}

/// Copies a file, or a folder with all that is in it, to where there is nothing yet.
pub struct Copy {
    number: u8,
    from: usize,
    to: usize,
    walk: Option<Walk>,
    now: Copying,
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
enum Copying {
    Begins,
    File(File, Part),
    Walks,
}

impl Copy {
    /// The number is of the hidden file that it uses.
    pub fn new(number: u8, from: &Path, to: &Path) -> Self {
        Self { number, from: from.len(), to: to.len(), walk: None, now: Copying::Begins }
    }

    /// True once all is there.
    pub fn step<B: Blocks>(
        &mut self,
        files: &mut Volume<B>,
        from: &mut Path,
        to: &mut Path,
        room: &mut [u8],
    ) -> Result<bool, Failure> {
        match &mut self.now {
            Copying::Begins => {
                if !from.stat(files)?.is_folder {
                    return self.open(files, from, to);
                }
                if from.has_inside(to) || from.on_card() == to.on_card() {
                    return Err(Failure::BadName);
                }
                to.prepare(files)?;
                files.make_folder(to.on_card())?;
                self.walk = Some(Walk::new());
                self.now = Copying::Walks;
            }
            Copying::File(file, part) => {
                let count = files.read(file, part.size(), room)?;
                if count > 0 {
                    part.add(files, &room[..count])?;
                } else {
                    part.finish(files, to, false)?;
                    self.now = Copying::Walks;
                    return Ok(self.walk.is_none());
                }
            }
            Copying::Walks => {
                let Some(walk) = &mut self.walk else { return Ok(true) };
                let Some(info) = walk.next(files, from)? else { return Ok(true) };
                to.follow(self.to, from, self.from)?;
                if info.is_folder {
                    files.make_folder(to.on_card())?;
                } else {
                    return self.open(files, from, to);
                }
            }
        }
        Ok(false)
    }

    fn open<B: Blocks>(&mut self, files: &mut Volume<B>, from: &Path, to: &Path) -> Result<bool, Failure> {
        match files.stat(to.on_card()) {
            Ok(_) => return Err(Failure::Exists),
            Err(Error::NotFound) => {}
            Err(error) => return Err(error.into()),
        }
        let file = files.open(from.on_card())?;
        self.now = Copying::File(file, Part::create(files, self.number, to)?);
        Ok(false)
    }

    /// Leaves no half of a file, wherever it was when it ended.
    pub fn give_up<B: Blocks>(&self, files: &mut Volume<B>) {
        part::forget(files, self.number);
    }
}

/// Moves something to where there may be something with the same name. Two folders become one, and a file gets a number
/// after its name when it is taken.
pub struct Join {
    from: usize,
    to: usize,
    now: Joining,
}

enum Joining {
    Begins,
    /// Gives what the first path leads to the name of the second.
    Moves,
    /// The same, with this number.
    Numbers(u32),
    /// The folder that all comes from is in the one that it goes to, and what is in it wants its name. It gets this number.
    StepsAside(u32),
    /// The first path leads to a folder that has to be emptied.
    Empties,
}

impl Join {
    pub fn new(from: &Path, to: &Path) -> Self {
        Self { from: from.len(), to: to.len(), now: Joining::Begins }
    }

    /// True once there is nothing left to move.
    pub fn step<B: Blocks>(&mut self, files: &mut Volume<B>, from: &mut Path, to: &mut Path) -> Result<bool, Failure> {
        match self.now {
            Joining::Begins => {
                let info = match files.stat(from.on_card()) {
                    // Whoever moves old files does not know if there are any.
                    Err(Error::NotFound) => return Ok(true),
                    info => info?,
                };
                let is_same = from.on_card() == to.on_card();
                if is_same && !info.is_folder {
                    return Ok(true);
                }
                if is_same || from.has_inside(to) {
                    return Err(Failure::BadName);
                }
                to.prepare(files)?;
                self.now = Joining::Moves;
            }
            Joining::Moves => match files.rename(from.on_card(), to.on_card()) {
                Ok(()) => return Ok(self.moved(from)),
                Err(Error::Exists) if to.len() == self.from && to.has_inside(from) => {
                    self.now = Joining::StepsAside(1);
                }
                Err(Error::Exists) => {
                    let has_folder = files.stat(to.on_card())?.is_folder;
                    self.now = match files.stat(from.on_card())?.is_folder {
                        true if has_folder => Joining::Empties,
                        true => return Err(Failure::Exists),
                        false => Joining::Numbers(1),
                    };
                }
                Err(error) => return Err(error.into()),
            },
            Joining::Numbers(number) => {
                to.number(number - 1, number)?;
                match files.rename(from.on_card(), to.on_card()) {
                    Ok(()) => return Ok(self.moved(from)),
                    Err(Error::Exists) => self.now = Joining::Numbers(number + 1),
                    Err(error) => return Err(error.into()),
                }
            }
            Joining::StepsAside(number) => {
                to.number(number - 1, number)?;
                match files.rename(&from.on_card()[..self.from], to.on_card()) {
                    Ok(()) => {
                        let length = to.len();
                        to.follow(length, from, self.from)?;
                        mem::swap(from, to);
                        to.cut(self.from);
                        self.from = length;
                        self.now = Joining::Moves;
                    }
                    Err(Error::Exists) => self.now = Joining::StepsAside(number + 1),
                    Err(error) => return Err(error.into()),
                }
            }
            Joining::Empties => {
                if from.enter(files, Place::START)?.is_some() {
                    to.follow(self.to, from, self.from)?;
                    self.now = Joining::Moves;
                } else {
                    files.delete(from.on_card())?;
                    return Ok(self.moved(from));
                }
            }
        }
        Ok(false)
    }

    fn moved(&mut self, from: &mut Path) -> bool {
        if from.len() == self.from {
            return true;
        }
        from.pop();
        self.now = Joining::Empties;
        false
    }
}
