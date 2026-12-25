// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_storage::{Blocks, Entry, Error, File, Info, Place, Storage};

/// What all of this asks of a card. The updater has the card for itself, and in the firmware it is behind a desk that
/// serves everybody.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Files {
    async fn open(&mut self, path: &str) -> Result<File, Error>;
    async fn create(&mut self, path: &str) -> Result<File, Error>;
    async fn stat(&mut self, path: &str) -> Result<Info, Error>;
    async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error>;
    /// Gives how much of it was written, which is less than all when something went wrong on the way.
    async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error>;
    /// As [`Storage::list`]. A name that no path can have comes as an empty one.
    async fn list(
        &mut self,
        folder: &str,
        from: Place,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error>;
    async fn make_folder(&mut self, path: &str) -> Result<(), Error>;
    async fn delete(&mut self, path: &str) -> Result<(), Error>;
    async fn rename(&mut self, from: &str, to: &str) -> Result<(), Error>;
    async fn replace(&mut self, from: &str, to: &str) -> Result<(), Error>;
}

impl<B: Blocks> Files for Storage<B> {
    async fn open(&mut self, path: &str) -> Result<File, Error> {
        self.open(path).await
    }

    async fn create(&mut self, path: &str) -> Result<File, Error> {
        self.create(path).await
    }

    async fn stat(&mut self, path: &str) -> Result<Info, Error> {
        self.stat(path).await
    }

    async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.read(file, at, into).await
    }

    async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.write(file, at, bytes).await
    }

    async fn list(
        &mut self,
        folder: &str,
        from: Place,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        let mut one = |entry: Entry<'_>| {
            let mut text = [0; 255];
            each(entry.name.text(&mut text).unwrap_or_default(), entry.info)
        };
        self.list(folder, from, &mut one).await
    }

    async fn make_folder(&mut self, path: &str) -> Result<(), Error> {
        self.make_folder(path).await
    }

    async fn delete(&mut self, path: &str) -> Result<(), Error> {
        self.delete(path).await
    }

    async fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.rename(from, to).await
    }

    async fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.replace(from, to).await
    }
}
