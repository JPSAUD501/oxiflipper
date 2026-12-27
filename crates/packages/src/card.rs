// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::Cell, ops::ControlFlow};

use oxiflipper_design::Text;
use oxiflipper_ports::{Card, Files, Folder, Path};
use oxiflipper_storage::{Error, File, Info, Place as InFolder};
use oxiflipper_update::{self as update, Files as _};

use crate::Place;

pub async fn is_file(card: &mut OnCard<'_, '_>, path: &str) -> Result<bool, Error> {
    match card.stat(path).await {
        Ok(info) => Ok(!info.is_folder),
        Err(Error::NotFound | Error::NotAFolder | Error::BadName) => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn kilobytes(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX)
}

/// A file in the folder of a package.
pub fn beside(place: &Place, name: &str) -> Text<200> {
    match place.as_str().rsplit_once('/') {
        Some((folder, _)) => Text::from_format(format_args!("{folder}/{name}")),
        None => Text::of(name),
    }
}

/// From the root of the card.
pub fn path(rest: &str) -> Result<Path<'_>, Error> {
    Folder::CARD.path(rest)
}

/// The card behind its desk, for what reads and installs packages. It tells how much was read.
pub struct OnCard<'t, 'p> {
    pub files: Files<'p>,
    /// How many kilobytes were read, and of how many.
    tell: Option<&'t dyn Fn(u32, u32)>,
    total: u64,
    read: Cell<u64>,
}

impl<'t, 'p> OnCard<'t, 'p> {
    pub const fn new(card: &'p dyn Card, tell: Option<&'t dyn Fn(u32, u32)>) -> Self {
        Self { files: Files::new(card), tell, total: 0, read: Cell::new(0) }
    }

    /// From here on so many bytes will be read, and it tells after each how far it is.
    pub fn count_to(&mut self, total: u64) {
        (self.total, self.read) = (total, Cell::new(0));
    }
}

impl update::Files for OnCard<'_, '_> {
    async fn open(&mut self, name: &str) -> Result<File, Error> {
        self.files.open(path(name)?).await
    }

    async fn create(&mut self, name: &str) -> Result<File, Error> {
        self.files.create(path(name)?).await
    }

    async fn stat(&mut self, name: &str) -> Result<Info, Error> {
        self.files.stat(path(name)?).await
    }

    async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let count = self.files.read(file, at, into).await?;
        if let Some(tell) = self.tell.filter(|_| self.total > 0) {
            let read = self.total.min(self.read.get() + count as u64);
            self.read.set(read);
            tell(kilobytes(read), kilobytes(self.total));
        }
        Ok(count)
    }

    async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.files.write(file, at, bytes).await?;
        Ok(bytes.len())
    }

    async fn list(
        &mut self,
        folder: &str,
        from: InFolder,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<InFolder>, Error> {
        self.files
            .list(path(folder)?, from, |listed| each(if listed.is_cut { "" } else { listed.name }, listed.info))
            .await
    }

    async fn make_folder(&mut self, name: &str) -> Result<(), Error> {
        self.files.make_folder(path(name)?).await
    }

    async fn delete(&mut self, name: &str) -> Result<(), Error> {
        self.files.delete(path(name)?).await
    }

    async fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.files.rename(path(from)?, path(to)?).await
    }

    async fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.files.replace(path(from)?, path(to)?).await
    }
}
