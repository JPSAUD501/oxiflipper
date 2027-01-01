// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::ops::{ControlFlow, Range};

use oxiflipper_storage::{Error, File, Info, Place, Space};

use super::files::{Files, MIXED_UP, copy, named};
use crate::{Answer, Ask, Card, Folder, Listed, Path, ROOM, Stand, Stop, Stopped};

/// Why plain code does not have what it waited for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Missed {
    /// It is time to stop.
    Stopped,
    Card(Error),
}

impl From<Stopped> for Missed {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

impl From<Error> for Missed {
    fn from(error: Error) -> Self {
        Self::Card(error)
    }
}

/// [`Files`] for plain code, which waits [where it stands](crate::Here). Each call does what the one with the same name does
/// there, and the code of none of those futures comes with it.
#[derive(Clone, Copy)]
pub struct PlainFiles<'p> {
    card: &'p dyn Card,
    here: Stand<'p>,
}

impl Files<'_> {
    /// The same files for plain code that stands here.
    pub const fn at<'t>(&'t mut self, here: Stand<'t>) -> PlainFiles<'t> {
        PlainFiles { card: self.card(), here }
    }
}

impl<'p> PlainFiles<'p> {
    pub const fn new(card: &'p dyn Card, here: Stand<'p>) -> Self {
        Self { card, here }
    }

    /// The same files for work that something else stops, or nothing.
    pub const fn with<'t>(self, stop: &'t Stop) -> PlainFiles<'t>
    where
        'p: 't,
    {
        PlainFiles { card: self.card, here: self.here.with(stop) }
    }

    pub const fn here(self) -> Stand<'p> {
        self.here
    }

    fn ask(&self, ask: Ask<'_>) -> Result<Answer, Missed> {
        self.here.ask(self.card, ask, None)
    }

    /// The same once more with the folder of the area, when that is missing.
    fn ask_in(&self, path: Path<'_>, ask: Ask<'_>) -> Result<Answer, Missed> {
        self.here.ask(self.card, ask, Some(path.folder()))
    }

    fn file(answer: Answer) -> Result<File, Missed> {
        if let Answer::File(file) = answer { Ok(file) } else { Err(MIXED_UP.into()) }
    }

    pub fn open(&self, path: Path<'_>) -> Result<File, Missed> {
        self.ask(Ask::Open(path)).and_then(Self::file)
    }

    pub fn create(&self, path: Path<'_>) -> Result<File, Missed> {
        self.ask_in(path, Ask::Create(path)).and_then(Self::file)
    }

    pub fn stat(&self, path: Path<'_>) -> Result<Info, Missed> {
        if let Answer::Info(info) = self.ask(Ask::Stat(path))? { Ok(info) } else { Err(MIXED_UP.into()) }
    }

    /// The same, and none when there is nothing.
    pub fn find(&self, path: Path<'_>) -> Result<Option<Info>, Missed> {
        match self.stat(path) {
            Ok(info) => Ok(Some(info)),
            Err(Missed::Card(Error::NotFound)) => Ok(None),
            Err(missed) => Err(missed),
        }
    }

    pub fn list(
        &self,
        folder: Path<'_>,
        from: Place,
        each: &mut dyn FnMut(Listed<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Missed> {
        let mut from = from;
        loop {
            let mut is_over = false;
            let mut one = |listed: Listed<'_>| {
                let flow = each(listed);
                is_over = flow.is_break();
                flow
            };
            let Answer::Next(next) = self.ask(Ask::List { folder, from, each: &mut one })? else {
                return Err(MIXED_UP.into());
            };
            match next {
                Some(place) if !is_over => from = place,
                next => return Ok(next),
            }
        }
    }

    pub fn read(&self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Missed> {
        let mut done = 0;
        while done < into.len() {
            let (place, room) = (at.checked_add(done as u64).ok_or(Error::TooLarge)?, into.len() - done);
            let mut keep = |bytes: &[u8]| done += copy(bytes, into.get_mut(done..).unwrap_or_default());
            match self.ask(Ask::Read { file, at: place, room, into: &mut keep })? {
                Answer::Count(0) => break,
                Answer::Count(_) => {}
                _ => return Err(MIXED_UP.into()),
            }
        }
        Ok(done)
    }

    pub fn write(&self, file: &mut File, at: u64, bytes: &[u8]) -> Result<(), Missed> {
        let mut at = at;
        for bytes in bytes.chunks(ROOM) {
            self.ask(Ask::Write { file, at, fill: &mut |room| copy(bytes, room) })?;
            at = at.checked_add(ROOM as u64).ok_or(Error::TooLarge)?;
        }
        Ok(())
    }

    pub fn shorten(&self, file: &mut File, size: u64) -> Result<(), Missed> {
        self.ask(Ask::Shorten { file, size }).map(drop)
    }

    pub fn make_folder(&self, path: Path<'_>) -> Result<(), Missed> {
        self.ask_in(path, Ask::MakeFolder(path)).map(drop)
    }

    pub fn delete(&self, path: Path<'_>) -> Result<(), Missed> {
        named(path)?;
        self.ask(Ask::Delete(path)).map(drop)
    }

    pub fn rename(&self, from: Path<'_>, to: Path<'_>) -> Result<(), Missed> {
        named(from)?;
        self.ask(Ask::Rename { from, to }).map(drop)
    }

    pub fn replace(&self, from: Path<'_>, to: Path<'_>) -> Result<(), Missed> {
        named(from)?;
        self.ask(Ask::Replace { from, to }).map(drop)
    }

    /// Saves a file in one go. `fill` writes all of it, a part each time.
    pub fn save(
        &self,
        path: Path<'_>,
        fill: &mut dyn FnMut(&mut PlainSaving<'_>) -> Result<(), Missed>,
    ) -> Result<(), Missed> {
        self.ask_in(path, Ask::Save(path))?;
        // Whatever goes wrong, nobody waits for the rest of it.
        let done = fill(&mut PlainSaving { files: *self }).and_then(|()| self.ask(Ask::Finish).map(drop));
        if done.is_err() {
            self.card.give_up();
        }
        done
    }

    pub fn mount(&self) -> Result<(), Missed> {
        self.ask(Ask::Mount).map(drop)
    }

    pub fn unmount(&self) -> Result<(), Missed> {
        self.ask(Ask::Unmount).map(drop)
    }

    pub fn space(&self) -> Result<Space, Missed> {
        if let Answer::Space(space) = self.ask(Ask::Space)? { Ok(space) } else { Err(MIXED_UP.into()) }
    }
}

/// Asks the card, and waits there for the answer. When something is not found and this folder could be why, it is made, and
/// then the same is asked once more.
pub fn ask(here: Stand<'_>, card: &dyn Card, ask: Ask<'_>, folder: Option<Folder>) -> Result<Answer, Missed> {
    let mut ask = ask;
    let once = |ask: &mut Ask<'_>| -> Result<Answer, Missed> { Ok(here.wait(wait(card, ask))??) };
    match (once(&mut ask), folder) {
        (Err(Missed::Card(Error::NotFound)), Some(folder)) => {
            for folder in folder.way() {
                once(&mut Ask::MakeFolder(folder.itself())).map(drop).or_else(but(Error::Exists))?;
            }
            once(&mut ask)
        }
        (answer, _) => answer,
    }
}

/// Waits for the answer to what may have to be asked again, and takes the question back when this is dropped.
async fn wait(card: &dyn Card, ask: &mut Ask<'_>) -> Result<Answer, Error> {
    struct Waiting<'c>(Option<&'c dyn Card>);
    impl Drop for Waiting<'_> {
        fn drop(&mut self) {
            if let Some(card) = self.0 {
                card.give_up();
            }
        }
    }

    let mut waiting = Waiting(Some(card));
    let answer = poll_fn(|cx| card.poll_ask(cx, ask)).await;
    waiting.0 = None;
    answer
}

/// For `or_else`, where one error of the card is none.
pub fn but(what: Error) -> impl FnOnce(Missed) -> Result<(), Missed> {
    move |missed| if missed == Missed::Card(what) { Ok(()) } else { Err(missed) }
}

/// As [`Saving`](crate::Saving), for plain code.
pub struct PlainSaving<'f> {
    files: PlainFiles<'f>,
}

impl PlainSaving<'_> {
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Missed> {
        bytes.chunks(ROOM).try_for_each(|bytes| self.files.ask(Ask::Append(&mut |room| copy(bytes, room))).map(drop))
    }

    pub fn copy(&mut self, file: &mut File, range: Range<u64>) -> Result<(), Missed> {
        self.files.ask(Ask::Copy { file, range }).map(drop)
    }

    pub fn keep(&mut self) -> Result<(), Missed> {
        self.files.ask(Ask::Keep).map(drop)
    }
}
