// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use crate::{Act, Entry, Error, File, Format, Info, Name, Place, Space, Stamp, System, Volume, blocks::Blocks};

/// The files of a card, for whoever has something else to do while the card works.
///
/// Each call is the [`Act`] of the same name, which says what it does, run as [`Blocks::run`] has it. One that is dropped was
/// made or never was, as far as anybody can see.
pub struct Storage<B>(Volume<B>);

impl<B: Blocks> Storage<B> {
    pub const fn new(card: B) -> Self {
        Self(Volume::new(card))
    }

    /// Does one thing, and waits for it.
    pub async fn ask(&mut self, act: Act<'_>) -> Result<(), Error> {
        let mut act = Some(act);
        self.run(&mut |volume| act.take().map_or(Ok(()), |act| volume.act(act))).await
    }

    /// Does several in one go, or any work between them, and waits for it.
    pub async fn run(&mut self, work: &mut dyn FnMut(&mut Volume<B>) -> Result<(), Error>) -> Result<(), Error> {
        let (volume, mut result) = (&mut self.0, Err(Error::Unfinished));
        B::run(&mut || result = work(volume)).await;
        result
    }

    /// The same, for who is inside of such work already.
    pub const fn plain(&mut self) -> &mut Volume<B> {
        &mut self.0
    }

    pub fn card(&mut self) -> &mut B {
        self.0.card()
    }

    pub fn is_held(&self) -> bool {
        self.0.is_held()
    }

    pub fn set_now(&mut self, now: Stamp) {
        self.0.set_now(now);
    }

    pub fn in_pieces(&mut self, in_pieces: bool) {
        self.0.in_pieces(in_pieces);
    }

    pub fn has_more(&self) -> bool {
        self.0.has_more()
    }

    pub fn system(&self) -> Option<System> {
        self.0.system()
    }

    pub fn let_go(&mut self) {
        self.0.let_go();
    }

    pub async fn tidy(&mut self) -> Result<(), Error> {
        self.ask(Act::Tidy).await
    }

    pub async fn mount(&mut self) -> Result<System, Error> {
        self.ask(Act::Mount).await?;
        self.system().ok_or(Error::Gone)
    }

    pub async fn unmount(&mut self) -> Result<(), Error> {
        self.ask(Act::Unmount).await
    }

    pub async fn rest(&mut self) -> Result<(), Error> {
        self.ask(Act::Rest).await
    }

    pub async fn stat(&mut self, path: &str) -> Result<Info, Error> {
        let mut info = Info::NOTHING;
        self.ask(Act::Stat(path, &mut info)).await?;
        Ok(info)
    }

    pub async fn list(
        &mut self,
        path: &str,
        from: Place,
        each: &mut dyn FnMut(Entry<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        let mut place = Some(from);
        self.ask(Act::List(path, &mut place, each)).await?;
        Ok(place)
    }

    pub async fn make_folder(&mut self, path: &str) -> Result<(), Error> {
        self.ask(Act::MakeFolder(path)).await
    }

    pub async fn delete(&mut self, path: &str) -> Result<(), Error> {
        self.ask(Act::Delete(path)).await
    }

    pub async fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.ask(Act::Rename(from, to)).await
    }

    pub async fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.ask(Act::Replace(from, to)).await
    }

    pub async fn space(&mut self) -> Result<Space, Error> {
        let mut space = Space { total: 0, free: 0 };
        self.ask(Act::Space(&mut space)).await?;
        Ok(space)
    }

    pub async fn label(&mut self) -> Result<Name<'_>, Error> {
        let mut length = 0;
        self.ask(Act::Label(&mut length)).await?;
        Ok(self.0.name(length))
    }

    pub async fn set_label(&mut self, label: &str) -> Result<(), Error> {
        self.ask(Act::SetLabel(label)).await
    }

    pub async fn open(&mut self, path: &str) -> Result<File, Error> {
        let mut file = File::NONE;
        self.ask(Act::Open(path, &mut file)).await?;
        Ok(file)
    }

    pub async fn hold(&mut self, path: &str) -> Result<File, Error> {
        let mut file = File::NONE;
        self.ask(Act::Hold(path, &mut file)).await?;
        Ok(file)
    }

    pub async fn create(&mut self, path: &str) -> Result<File, Error> {
        self.ask(Act::Create(path)).await?;
        self.open(path).await
    }

    pub async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let mut count = 0;
        self.ask(Act::Read(file, at, into, &mut count)).await?;
        Ok(count)
    }

    pub async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        let mut count = 0;
        self.ask(Act::Write(file, at, bytes, &mut count)).await?;
        Ok(count)
    }

    pub async fn write_over(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        let mut count = 0;
        self.ask(Act::WriteOver(file, at, bytes, &mut count)).await?;
        Ok(count)
    }

    pub async fn lengthen(&mut self, file: &mut File, size: u64) -> Result<u64, Error> {
        self.ask(Act::Lengthen(file, size)).await?;
        Ok(file.size())
    }

    pub async fn shorten(&mut self, file: &mut File, size: u64) -> Result<(), Error> {
        self.ask(Act::Shorten(file, size)).await
    }

    pub async fn save<'v>(&'v mut self, path: &'v str) -> Result<Save<'v, B>, Error> {
        self.ask(Act::Save(path)).await?;
        let in_pieces = core::mem::take(&mut self.0.in_pieces);
        Ok(Save { storage: self, in_pieces })
    }

    /// All of a format. `progress` gets how much is done, in percent.
    pub async fn format(&mut self, label: &str, serial: u32, progress: &mut dyn FnMut(u8)) -> Result<System, Error> {
        let mut format = self.start_format(label, serial).await?;
        loop {
            let (percent, system) = self.go_on_formatting(&mut format).await?;
            progress(percent);
            if let Some(system) = system {
                return Ok(system);
            }
        }
    }

    pub async fn start_format(&mut self, label: &str, serial: u32) -> Result<Format, Error> {
        let mut format = Format::NOTHING;
        self.ask(Act::StartFormat(label, serial, &mut format)).await?;
        Ok(format)
    }

    /// Gives how much is done, in percent, and after the last step what the card has now.
    pub async fn go_on_formatting(&mut self, format: &mut Format) -> Result<(u8, Option<System>), Error> {
        self.ask(Act::GoOnFormatting(format)).await?;
        Ok((format.percent(), self.system()))
    }
}

/// A file on its way to the card. Dropping this gives everything back.
#[must_use = "nothing is saved until it is finished"]
pub struct Save<'v, B> {
    storage: &'v mut Storage<B>,
    in_pieces: bool,
}

impl<B: Blocks> Save<'_, B> {
    /// How many bytes it has until now.
    pub fn size(&self) -> u64 {
        self.storage.0.saved()
    }

    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.storage.ask(Act::SaveBytes(bytes)).await
    }

    pub async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let mut count = 0;
        self.storage.ask(Act::SaveRead(file, at, into, &mut count)).await?;
        Ok(count)
    }

    /// It is [`Act::SaveKeep`].
    pub async fn keep(self) -> Result<Self, Error> {
        self.storage.ask(Act::SaveKeep).await?;
        Ok(self)
    }

    pub async fn finish(self) -> Result<(), Error> {
        self.storage.0.in_pieces = self.in_pieces;
        self.storage.ask(Act::SaveFinish).await
    }
}

impl<B> Drop for Save<'_, B> {
    fn drop(&mut self) {
        self.storage.0.in_pieces = self.in_pieces;
    }
}
