// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::ops::{ControlFlow, Range};

use oxiflipper_storage::{Error, File, Info, Place, Space};

use super::ask::{Kind, With};
use crate::{Ask, Card, Files, Found, Listed, Path, Stand, Stop, Stopped};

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

    fn ask<T: Found>(&self, ask: Ask<'_>) -> Result<T, Missed> {
        let mut ask = ask;
        self.here.ask(self.card, &mut ask, None)?;
        Ok(T::found(&ask))
    }

    fn file(&self, ask: Ask<'_>) -> Result<File, Missed> {
        let (mut ask, mut file) = (ask, File::NONE);
        self.here.ask(self.card, &mut ask, Some(&mut file))?;
        Ok(file)
    }

    pub fn open(&self, path: Path<'_>) -> Result<File, Missed> {
        self.file(Ask::about(Kind::Open, path))
    }

    pub fn create(&self, path: Path<'_>) -> Result<File, Missed> {
        self.file(Ask::about(Kind::Create, path))
    }

    pub fn stat(&self, path: Path<'_>) -> Result<Info, Missed> {
        self.ask(Ask::about(Kind::Stat, path))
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
        self.ask(Ask::list(folder, from, each))
    }

    pub fn read(&self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Missed> {
        self.ask(Ask::read(file, at, With::Into(into)))
    }

    pub fn write(&self, file: &mut File, at: u64, bytes: &[u8]) -> Result<(), Missed> {
        self.ask(Ask::write(file, at, bytes))
    }

    pub fn shorten(&self, file: &mut File, size: u64) -> Result<(), Missed> {
        self.ask(Ask::of(Kind::Shorten, file, size))
    }

    /// Does a part of it, as [`Files::lengthen`], and says how long the file is now.
    pub fn lengthen(&self, file: &mut File, size: u64) -> Result<u64, Missed> {
        self.ask(Ask::of(Kind::Lengthen, file, size))
    }

    pub fn make_folder(&self, path: Path<'_>) -> Result<(), Missed> {
        self.ask(Ask::about(Kind::MakeFolder, path))
    }

    pub fn delete(&self, path: Path<'_>) -> Result<(), Missed> {
        self.ask(Ask::about(Kind::Delete, path))
    }

    pub fn rename(&self, from: Path<'_>, to: Path<'_>) -> Result<(), Missed> {
        self.ask(Ask::move_to(Kind::Rename, from, to))
    }

    pub fn replace(&self, from: Path<'_>, to: Path<'_>) -> Result<(), Missed> {
        self.ask(Ask::move_to(Kind::Replace, from, to))
    }

    /// Saves a file in one go. `fill` writes all of it, a part each time.
    pub fn save(
        &self,
        path: Path<'_>,
        fill: &mut dyn FnMut(&mut PlainSaving<'_>) -> Result<(), Missed>,
    ) -> Result<(), Missed> {
        self.ask::<()>(Ask::about(Kind::Save, path))?;
        // Whatever goes wrong, nobody waits for the rest of it.
        let done = fill(&mut PlainSaving { files: *self }).and_then(|()| self.ask(Ask::new(Kind::Finish)));
        if done.is_err() {
            self.card.give_up();
        }
        done
    }

    pub fn mount(&self) -> Result<(), Missed> {
        self.ask(Ask::new(Kind::Mount))
    }

    pub fn unmount(&self) -> Result<(), Missed> {
        self.ask(Ask::new(Kind::Unmount))
    }

    pub fn space(&self) -> Result<Space, Missed> {
        self.ask(Ask::new(Kind::Space))
    }
}

/// Asks the card, and waits there for the answer, which comes on the question. When this stops before that, the question
/// is taken back.
pub fn ask(here: Stand<'_>, card: &dyn Card, ask: &mut Ask<'_>, opened: Option<&mut File>) -> Result<(), Missed> {
    let mut opened = opened;
    let answer = here.wait(poll_fn(|cx| card.poll_ask(cx, ask, opened.as_deref_mut())));
    if answer.is_err() {
        card.give_up();
    }
    Ok(answer??)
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
        self.files.ask(Ask::append(With::From(bytes), None))
    }

    pub fn copy(&mut self, file: &mut File, range: Range<u64>) -> Result<(), Missed> {
        self.files.ask(Ask::copy(file, range, None))
    }

    pub fn keep(&mut self) -> Result<(), Missed> {
        self.files.ask(Ask::new(Kind::Keep))
    }
}
