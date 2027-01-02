// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_rescue::finish;
use oxiflipper_storage::{Blocks, Entry, Error, File, Info, Place, Storage};

/// What all of this asks of a card. The updater has the card for itself. In the firmware it is behind a desk that serves
/// everybody, and whoever asks waits
/// where it stands until it is its turn.
pub trait Files {
    fn open(&mut self, path: &str) -> Result<File, Error>;
    fn create(&mut self, path: &str) -> Result<File, Error>;
    fn stat(&mut self, path: &str) -> Result<Info, Error>;
    fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error>;
    /// Gives how much of it was written, which is less than all when something went wrong on the way.
    fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error>;
    /// As [`Storage::list`]. A name that no path can have comes as an empty one.
    fn list(
        &mut self,
        folder: &str,
        from: Place,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error>;
    fn make_folder(&mut self, path: &str) -> Result<(), Error>;
    fn delete(&mut self, path: &str) -> Result<(), Error>;
    fn rename(&mut self, from: &str, to: &str) -> Result<(), Error>;
    fn replace(&mut self, from: &str, to: &str) -> Result<(), Error>;
}

/// For a program that has the card for itself: its [`Blocks`] never make anybody wait.
impl<B: Blocks> Files for Storage<B> {
    fn open(&mut self, path: &str) -> Result<File, Error> {
        finish(self.open(path))
    }

    fn create(&mut self, path: &str) -> Result<File, Error> {
        finish(self.create(path))
    }

    fn stat(&mut self, path: &str) -> Result<Info, Error> {
        finish(self.stat(path))
    }

    fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        finish(self.read(file, at, into))
    }

    fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        finish(self.write(file, at, bytes))
    }

    fn list(
        &mut self,
        folder: &str,
        from: Place,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        let mut one = |entry: Entry<'_>| {
            let mut text = [0; 255];
            each(entry.name.text(&mut text).unwrap_or_default(), entry.info)
        };
        finish(self.list(folder, from, &mut one))
    }

    fn make_folder(&mut self, path: &str) -> Result<(), Error> {
        finish(self.make_folder(path))
    }

    fn delete(&mut self, path: &str) -> Result<(), Error> {
        finish(self.delete(path))
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        finish(self.rename(from, to))
    }

    fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        finish(self.replace(from, to))
    }
}
