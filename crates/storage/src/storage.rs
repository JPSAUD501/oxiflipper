// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use crate::{
    Entry, Error, File, Format, Info, Name, Place, Space, Stamp, System,
    blocks::Blocks,
    plain::{self, Volume},
};

/// The files of a card, for whoever has something else to do while the card works.
///
/// Each call is the one of the same name of a [`Volume`], which says what it does, run as [`Blocks::run`] has it. One that
/// is dropped was made or never was, as far as anybody can see.
pub struct Storage<B>(Volume<B>);

impl<B: Blocks> Storage<B> {
    pub const fn new(card: B) -> Self {
        Self(Volume::new(card))
    }

    /// Runs several calls as one, or any work between them.
    pub async fn run<'v, T>(
        &'v mut self,
        work: impl FnOnce(&'v mut Volume<B>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        call::<B, _>(self.0.card().lend(), || work(&mut self.0)).await
    }

    /// The same, for who is inside of such work already.
    pub const fn plain(&mut self) -> &mut Volume<B> {
        &mut self.0
    }

    /// It is [`Volume::card`].
    pub fn card(&mut self) -> &mut B {
        self.0.card()
    }

    /// It is [`Volume::is_held`].
    pub fn is_held(&self) -> bool {
        self.0.is_held()
    }

    /// It is [`Volume::set_now`].
    pub fn set_now(&mut self, now: Stamp) {
        self.0.set_now(now);
    }

    /// It is [`Volume::in_pieces`].
    pub fn in_pieces(&mut self, in_pieces: bool) {
        self.0.in_pieces(in_pieces);
    }

    /// It is [`Volume::has_more`].
    pub fn has_more(&self) -> bool {
        self.0.has_more()
    }

    /// It is [`Volume::system`].
    pub fn system(&self) -> Option<System> {
        self.0.system()
    }

    /// It is [`Volume::let_go`].
    pub fn let_go(&mut self) {
        self.0.let_go();
    }

    /// It is [`Volume::tidy`].
    pub async fn tidy(&mut self) -> Result<(), Error> {
        self.run(Volume::tidy).await
    }

    /// It is [`Volume::mount`].
    pub async fn mount(&mut self) -> Result<System, Error> {
        self.run(Volume::mount).await
    }

    /// It is [`Volume::unmount`].
    pub async fn unmount(&mut self) -> Result<(), Error> {
        self.run(Volume::unmount).await
    }

    /// It is [`Volume::rest`].
    pub async fn rest(&mut self) -> Result<(), Error> {
        self.run(Volume::rest).await
    }

    /// It is [`Volume::stat`].
    pub async fn stat(&mut self, path: &str) -> Result<Info, Error> {
        self.run(|volume| volume.stat(path)).await
    }

    /// It is [`Volume::list`].
    pub async fn list(
        &mut self,
        path: &str,
        from: Place,
        each: &mut dyn FnMut(Entry<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        self.run(|volume| volume.list(path, from, each)).await
    }

    /// It is [`Volume::make_folder`].
    pub async fn make_folder(&mut self, path: &str) -> Result<(), Error> {
        self.run(|volume| volume.make_folder(path)).await
    }

    /// It is [`Volume::delete`].
    pub async fn delete(&mut self, path: &str) -> Result<(), Error> {
        self.run(|volume| volume.delete(path)).await
    }

    /// It is [`Volume::rename`].
    pub async fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.run(|volume| volume.rename(from, to)).await
    }

    /// It is [`Volume::replace`].
    pub async fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.run(|volume| volume.replace(from, to)).await
    }

    /// It is [`Volume::space`].
    pub async fn space(&mut self) -> Result<Space, Error> {
        self.run(Volume::space).await
    }

    /// It is [`Volume::label`].
    pub async fn label(&mut self) -> Result<Name<'_>, Error> {
        self.run(Volume::label).await
    }

    /// It is [`Volume::set_label`].
    pub async fn set_label(&mut self, label: &str) -> Result<(), Error> {
        self.run(|volume| volume.set_label(label)).await
    }

    /// It is [`Volume::open`].
    pub async fn open(&mut self, path: &str) -> Result<File, Error> {
        self.run(|volume| volume.open(path)).await
    }

    /// It is [`Volume::hold`].
    pub async fn hold(&mut self, path: &str) -> Result<File, Error> {
        self.run(|volume| volume.hold(path)).await
    }

    /// It is [`Volume::create`].
    pub async fn create(&mut self, path: &str) -> Result<File, Error> {
        self.run(|volume| volume.create(path)).await
    }

    /// It is [`Volume::read`].
    pub async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.run(|volume| volume.read(file, at, into)).await
    }

    /// It is [`Volume::write`].
    pub async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.run(|volume| volume.write(file, at, bytes)).await
    }

    /// It is [`Volume::write_over`].
    pub async fn write_over(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.run(|volume| volume.write_over(file, at, bytes)).await
    }

    /// It is [`Volume::lengthen`].
    pub async fn lengthen(&mut self, file: &mut File, size: u64) -> Result<u64, Error> {
        self.run(|volume| volume.lengthen(file, size)).await
    }

    /// It is [`Volume::shorten`].
    pub async fn shorten(&mut self, file: &mut File, size: u64) -> Result<(), Error> {
        self.run(|volume| volume.shorten(file, size)).await
    }

    /// It is [`Volume::save`].
    pub async fn save<'v>(&'v mut self, path: &'v str) -> Result<Save<'v, B>, Error> {
        self.run(|volume| volume.save(path)).await.map(Save)
    }

    /// It is [`Volume::format`].
    pub async fn format(&mut self, label: &str, serial: u32, progress: &mut dyn FnMut(u8)) -> Result<System, Error> {
        self.run(|volume| volume.format(label, serial, progress)).await
    }

    /// It is [`Volume::start_format`].
    pub async fn start_format(&mut self, label: &str, serial: u32) -> Result<Format, Error> {
        self.run(|volume| volume.start_format(label, serial)).await
    }

    /// It is [`Volume::go_on_formatting`].
    pub async fn go_on_formatting(&mut self, format: &mut Format) -> Result<(u8, Option<System>), Error> {
        self.run(|volume| volume.go_on_formatting(format)).await
    }
}

async fn call<B: Blocks, T>(
    lend: impl Future<Output = Result<impl Sized, Error>>,
    work: impl FnOnce() -> Result<T, Error>,
) -> Result<T, Error> {
    let (mut work, mut done) = (Some(work), None);
    run::<B>(lend, &mut || done = work.take().map(|work| work())).await?;
    // It is there, because the work was done.
    done.unwrap_or(Err(Error::Unfinished))
}

/// All that waits, once for each kind of blocks. A copy of it for each call would be larger than the calls.
async fn run<B: Blocks>(
    lend: impl Future<Output = Result<impl Sized, Error>>,
    work: &mut dyn FnMut(),
) -> Result<(), Error> {
    let _lent = lend.await?;
    B::run(work).await;
    Ok(())
}

/// A file on its way to the card, as [`plain::Save`] is. Dropping this gives everything back.
#[must_use = "nothing is saved until it is finished"]
pub struct Save<'v, B>(plain::Save<'v, B>);

impl<'v, B: Blocks> Save<'v, B> {
    /// Runs several calls as one.
    pub async fn run<T>(&mut self, work: impl FnOnce(&mut plain::Save<'v, B>) -> Result<T, Error>) -> Result<T, Error> {
        call::<B, _>(self.0.card().lend(), || work(&mut self.0)).await
    }

    /// It is [`plain::Save::write`].
    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.run(|save| save.write(bytes)).await
    }

    /// It is [`plain::Save::read`].
    pub async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.run(|save| save.read(file, at, into)).await
    }

    /// It is [`plain::Save::size`].
    pub fn size(&self) -> u64 {
        self.0.size()
    }

    /// It is [`plain::Save::keep`].
    pub async fn keep(mut self) -> Result<Self, Error> {
        call::<B, _>(self.0.card().lend(), || self.0.keep()).await.map(Self)
    }

    /// It is [`plain::Save::finish`].
    pub async fn finish(mut self) -> Result<(), Error> {
        call::<B, _>(self.0.card().lend(), || self.0.finish()).await
    }
}
