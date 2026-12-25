// SPDX-License-Identifier: GPL-3.0-only

use core::{fmt::Write as _, future::Future, ops::ControlFlow};

use oxiflipper_design::Line;
use oxiflipper_kit::{Entry, Over, Trouble};
use oxiflipper_ports::{Files as Card, Folder, Path};
use oxiflipper_storage::{Error, Place};

/// The files that an app may have, as it knows them from [`oxiflipper_kit::Files`]. A name that it gives is a text from
/// anywhere, and whoever has the files decides whether there is something of the app behind it.
pub trait Files {
    fn list(
        &mut self,
        folder: &str,
        each: &mut dyn FnMut(Entry<'_>) -> bool,
    ) -> impl Future<Output = Result<(), Trouble>>;

    /// Less than there is room for is the end.
    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> impl Future<Output = Result<usize, Trouble>>;

    /// Asks for pieces until the end, and only then is the file there. When there is a trouble it asks no more.
    fn save(&mut self, name: &str, over: Over, pieces: &mut impl Pieces) -> impl Future<Output = Result<(), Trouble>>;

    fn rename(&mut self, name: &str, to: &str) -> impl Future<Output = Result<(), Trouble>>;

    fn delete(&mut self, name: &str) -> impl Future<Output = Result<(), Trouble>>;
}

/// What is saved comes from the app, a piece at a time.
pub trait Pieces {
    fn next(&mut self) -> impl Future<Output = Piece<'_>>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece<'a> {
    Bytes(&'a [u8]),
    /// That was all of it.
    End,
    /// The app is over. The file from before stays.
    Nobody,
}

/// The folder of an app on the card, and the one file that the person opened it with.
///
/// While it saves, nobody else has the card. That ends with the time that the app has for an event.
pub struct Home<'c> {
    card: Card<'c>,
    /// In `/ext/apps_data`, as its package says.
    folder: Line,
    /// From the root of the card, without the first `/`. The app may only read it.
    chosen: Option<Line>,
}

const ALL: &str = "apps_data";

impl<'c> Home<'c> {
    /// `folder` is from a [`Card`](oxiflipper_calls::Card), so it is one name. `chosen` is as the app hears of it: from the
    /// root of the card, with a `/` first.
    pub fn new(card: Card<'c>, folder: &str, chosen: Option<&str>) -> Option<Self> {
        let line = |text: &str| {
            let mut line = Line::default();
            line.write_str(text).ok().map(|()| line)
        };
        let is_one_name = !folder.is_empty() && !folder.contains('/');
        let chosen = match chosen {
            Some(chosen) => Some(line(chosen.strip_prefix('/')?)?),
            None => None,
        };
        Some(Self { card, folder: line(folder).filter(|_| is_one_name)?, chosen })
    }

    /// Where a name of the app is on the card. There is no name for anything outside of its folder.
    fn place<'n>(&self, name: &str, whole: &'n mut Line) -> Result<Path<'n>, Trouble> {
        *whole = Line::default();
        let between = if name.is_empty() { "" } else { "/" };
        // It has to be a path by itself. Behind the folder, one that starts with a `/` would only look like it.
        Folder::CARD.path(name).map_err(trouble)?;
        write!(whole, "{ALL}/{}{between}{name}", self.folder.as_str()).map_err(|_| Trouble::BadName)?;
        Folder::CARD.path(whole.as_str()).map_err(trouble)
    }

    async fn make(&mut self) -> Result<(), Trouble> {
        let mut whole = Line::default();
        for folder in [Folder::CARD.path(ALL).map_err(trouble)?, self.place("", &mut whole)?] {
            match self.card.make_folder(folder).await {
                Ok(()) | Err(Error::Exists) => {}
                Err(error) => return Err(trouble(error)),
            }
        }
        Ok(())
    }
}

impl Files for Home<'_> {
    async fn list(&mut self, folder: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        let mut whole = Line::default();
        let place = self.place(folder, &mut whole)?;
        let found = self.card.list(place, Place::START, |listed| {
            let entry = Entry {
                name: listed.name,
                is_folder: listed.info.is_folder,
                size: u32::try_from(listed.info.size).unwrap_or(u32::MAX),
            };
            if each(entry) { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
        });
        match found.await {
            // An app that never saved has no folder yet.
            Err(Error::NotFound) if folder.is_empty() => Ok(()),
            found => found.map(drop).map_err(trouble),
        }
    }

    async fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        let mut whole = Line::default();
        let is_chosen = |chosen: &&Line| name.strip_prefix('/') == Some(chosen.as_str());
        let place = match self.chosen.as_ref().filter(is_chosen) {
            Some(chosen) => Folder::CARD.path(chosen.as_str()).map_err(trouble)?,
            None => self.place(name, &mut whole)?,
        };
        let mut file = self.card.open(place).await.map_err(trouble)?;
        self.card.read(&mut file, from.into(), into).await.map_err(trouble)
    }

    async fn save(&mut self, name: &str, over: Over, pieces: &mut impl Pieces) -> Result<(), Trouble> {
        let mut whole = Line::default();
        let place = self.place(name, &mut whole)?;
        if over == Over::Nothing {
            match self.card.stat(place).await {
                Ok(_) => return Err(Trouble::Taken),
                Err(Error::NotFound) => {}
                Err(error) => return Err(trouble(error)),
            }
        }
        let mut home = Line::default();
        if self.card.stat(self.place("", &mut home)?).await == Err(Error::NotFound) {
            self.make().await?;
        }
        let mut saving = self.card.save(place).await.map_err(trouble)?;
        loop {
            match pieces.next().await {
                Piece::Bytes(bytes) => saving.write(bytes).await.map_err(trouble)?,
                Piece::End => return saving.finish().await.map_err(trouble),
                // Nobody hears this any more.
                Piece::Nobody => return Err(Trouble::Gone),
            }
        }
    }

    async fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        let (mut from, mut into) = (Line::default(), Line::default());
        let (from, to) = (self.place(named(name)?, &mut from)?, self.place(named(to)?, &mut into)?);
        self.card.rename(from, to).await.map_err(trouble)
    }

    async fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        let mut whole = Line::default();
        let place = self.place(named(name)?, &mut whole)?;
        self.card.delete(place).await.map_err(trouble)
    }
}

/// The folder itself is not the app's to delete.
fn named(name: &str) -> Result<&str, Trouble> {
    if name.is_empty() { Err(Trouble::BadName) } else { Ok(name) }
}

fn trouble(error: Error) -> Trouble {
    match error {
        Error::Gone | Error::Unknown => Trouble::NoCard,
        Error::Full | Error::FolderFull | Error::TooLarge | Error::NoLog => Trouble::Full,
        Error::Exists => Trouble::Taken,
        Error::NotFound | Error::Changed => Trouble::Gone,
        Error::Protected | Error::NotEmpty => Trouble::Protected,
        Error::BadName | Error::NotAFolder | Error::IsAFolder | Error::Inside => Trouble::BadName,
        Error::Damaged | Error::Corrupt => Trouble::Damaged,
    }
}
