// SPDX-License-Identifier: GPL-3.0-only

//! [`Volume::act`] by the names of what there is to do, for plain code that asks for many things one after the other.

use core::ops::ControlFlow;

use crate::{Act, Entry, Error, File, Info, Name, Place, Space, Volume, blocks::Blocks};

impl<B: Blocks> Volume<B> {
    pub fn stat(&mut self, path: &str) -> Result<Info, Error> {
        let mut info = Info::NOTHING;
        self.act(Act::Stat(path, &mut info))?;
        Ok(info)
    }

    pub fn list(
        &mut self,
        path: &str,
        from: Place,
        each: &mut dyn FnMut(Entry<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        let mut place = Some(from);
        self.act(Act::List(path, &mut place, each))?;
        Ok(place)
    }

    pub fn make_folder(&mut self, path: &str) -> Result<(), Error> {
        self.act(Act::MakeFolder(path))
    }

    pub fn delete(&mut self, path: &str) -> Result<(), Error> {
        self.act(Act::Delete(path))
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.act(Act::Rename(from, to))
    }

    pub fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.act(Act::Replace(from, to))
    }

    pub fn space(&mut self) -> Result<Space, Error> {
        let mut space = Space { total: 0, free: 0 };
        self.act(Act::Space(&mut space))?;
        Ok(space)
    }

    pub fn label(&mut self) -> Result<Name<'_>, Error> {
        let mut length = 0;
        self.act(Act::Label(&mut length))?;
        Ok(self.name(length))
    }

    pub fn open(&mut self, path: &str) -> Result<File, Error> {
        let mut file = File::NONE;
        self.act(Act::Open(path, &mut file))?;
        Ok(file)
    }

    pub fn create(&mut self, path: &str) -> Result<File, Error> {
        self.act(Act::Create(path))?;
        self.open(path)
    }

    /// Gives how much it was, which is less than there is room for only at the end.
    pub fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let mut count = 0;
        self.act(Act::Read(file, at, into, &mut count))?;
        Ok(count)
    }

    /// Gives how much it was, which can be a part.
    pub fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        let mut count = 0;
        self.act(Act::Write(file, at, bytes, &mut count))?;
        Ok(count)
    }
}
