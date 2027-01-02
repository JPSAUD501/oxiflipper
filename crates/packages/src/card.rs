// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::Cell, fmt::Write as _, ops::ControlFlow};

use oxiflipper_design::Text;
use oxiflipper_ports::{Folder, Missed, Path, PlainFiles};
use oxiflipper_storage::{Error, File, Info, Place as InFolder};
use oxiflipper_update as update;

use crate::Place;

pub fn is_file(files: PlainFiles<'_>, name: &str) -> Result<bool, Missed> {
    match path(name).map_err(Missed::from).and_then(|path| files.stat(path)) {
        Ok(info) => Ok(!info.is_folder),
        Err(Missed::Card(Error::NotFound | Error::NotAFolder | Error::BadName)) => Ok(false),
        Err(missed) => Err(missed),
    }
}

pub fn kilobytes(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX)
}

/// The folder that a package is in. It is nothing at the root.
pub(crate) fn folder_of(place: &Place) -> &str {
    place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// A file in the folder of a package. A name that is too long ends where there is no more room, and no file has it then.
#[inline(never)]
pub fn beside(place: &Place, name: &str) -> Text<200> {
    let place = place.as_str();
    let end = place.bytes().rposition(|letter| letter == b'/').map_or(0, |at| at + 1);
    let mut path = Text::default();
    let _ = path.write_str(place.get(..end).unwrap_or_default()).and_then(|()| path.write_str(name));
    path
}

/// These after each other, as far as there is room for them.
pub(crate) fn joined<const BYTES: usize>(parts: &[&str]) -> Text<BYTES> {
    let mut text = Text::default();
    let _ = parts.iter().all(|part| text.write_str(part).is_ok());
    text
}

/// From the root of the card.
pub fn path(rest: &str) -> Result<Path<'_>, Error> {
    Folder::CARD.path(rest)
}

/// The card behind its desk, for what reads and installs packages. It tells how much was read.
///
/// When it is time to stop, all that is asked for from then on is [`Error::Gone`], as with a card that went away.
pub struct OnCard<'t, 'p> {
    pub files: PlainFiles<'p>,
    /// How many kilobytes were read, and of how many.
    tell: Option<&'t dyn Fn(u32, u32)>,
    total: u64,
    read: Cell<u64>,
}

impl<'t, 'p> OnCard<'t, 'p> {
    pub const fn new(files: PlainFiles<'p>, tell: Option<&'t dyn Fn(u32, u32)>) -> Self {
        Self { files, tell, total: 0, read: Cell::new(0) }
    }

    /// From here on so many bytes will be read, and it tells after each how far it is.
    pub fn count_to(&mut self, total: u64) {
        (self.total, self.read) = (total, Cell::new(0));
    }
}

const fn of_card(missed: Missed) -> Error {
    match missed {
        Missed::Stopped => Error::Gone,
        Missed::Card(error) => error,
    }
}

impl update::Files for OnCard<'_, '_> {
    fn open(&mut self, name: &str) -> Result<File, Error> {
        self.files.open(path(name)?).map_err(of_card)
    }

    fn create(&mut self, name: &str) -> Result<File, Error> {
        self.files.create(path(name)?).map_err(of_card)
    }

    fn stat(&mut self, name: &str) -> Result<Info, Error> {
        self.files.stat(path(name)?).map_err(of_card)
    }

    fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let count = self.files.read(file, at, into).map_err(of_card)?;
        if let Some(tell) = self.tell.filter(|_| self.total > 0) {
            let read = self.total.min(self.read.get() + count as u64);
            self.read.set(read);
            tell(kilobytes(read), kilobytes(self.total));
        }
        Ok(count)
    }

    fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.files.write(file, at, bytes).map_err(of_card)?;
        Ok(bytes.len())
    }

    fn list(
        &mut self,
        folder: &str,
        from: InFolder,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<InFolder>, Error> {
        let mut one =
            |listed: oxiflipper_ports::Listed<'_>| each(if listed.is_cut { "" } else { listed.name }, listed.info);
        self.files.list(path(folder)?, from, &mut one).map_err(of_card)
    }

    fn make_folder(&mut self, name: &str) -> Result<(), Error> {
        self.files.make_folder(path(name)?).map_err(of_card)
    }

    fn delete(&mut self, name: &str) -> Result<(), Error> {
        self.files.delete(path(name)?).map_err(of_card)
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.files.rename(path(from)?, path(to)?).map_err(of_card)
    }

    fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.files.replace(path(from)?, path(to)?).map_err(of_card)
    }
}
