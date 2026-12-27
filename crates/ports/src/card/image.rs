// SPDX-License-Identifier: GPL-3.0-only

//! A disk image, which is a card of its own in a file of the card. Its files need the same code as those of the card, so
//! whoever has the card has the images too, and no job brings a second copy along.

use core::cell::Cell;
use core::str;
use core::task::{Context, Poll};

use oxiflipper_storage::{BLOCK, Block, Blocks, Error, Fault, File};

use crate::{Answer, Ask, Card, Desk, Files, Folder, Path, Slot};

/// The slot for one disk image. What is asked of it as a [`Card`] is about the files of the image that is in it, where each
/// path begins as on the card. A job uses it through [`with_image`].
pub trait Images: Card {
    /// The next [`Ask::Mount`] is for this one.
    fn put(&self, image: Path<'_>);
}

/// Opens an image, does something with its files, and closes it with all that was written.
///
/// When this is dropped, the image is as a card that was pulled out, and the next one that is opened takes its place.
pub async fn with_image<T, E: From<Error>>(
    images: &dyn Images,
    image: Path<'_>,
    work: impl AsyncFnOnce(&dyn Card) -> Result<T, E>,
) -> Result<T, E> {
    images.put(image);
    let mut slot = Slot::new(images);
    slot.mount().await?;
    let done = work(images).await;
    let closed = slot.unmount().await;
    done.and_then(|done| closed.map(|()| done).map_err(E::from))
}

/// The slot itself. Its [`desk`](Self::desk) is served like that of the card, over a storage of [`Disk::Image`].
#[derive(Default)]
pub struct ImageSlot {
    desk: Desk,
    path: Cell<Name>,
}

#[derive(Clone, Copy)]
struct Name {
    bytes: [u8; Path::LONGEST],
    length: usize,
}

impl Default for Name {
    fn default() -> Self {
        Self { bytes: [0; Path::LONGEST], length: 0 }
    }
}

impl ImageSlot {
    pub const fn new() -> Self {
        Self { desk: Desk::new(), path: Cell::new(Name { bytes: [0; Path::LONGEST], length: 0 }) }
    }

    pub const fn desk(&self) -> &Desk {
        &self.desk
    }

    /// The blocks of the image that is put in. `card` is a desk that nobody else has, because the image is tidied up on
    /// its own when it was not used for a while.
    pub const fn blocks<'a>(&'a self, card: &'a dyn Card) -> Image<'a> {
        Image { slot: self, files: Files::new(card), file: None }
    }
}

impl Card for ImageSlot {
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Error>> {
        self.desk.poll_ask(cx, ask)
    }

    fn give_up(&self) {
        self.desk.give_up();
    }
}

impl Images for ImageSlot {
    fn put(&self, image: Path<'_>) {
        let mut name = Name::default();
        name.length = image.write(&mut name.bytes);
        self.path.set(name);
    }
}

/// The blocks of a disk image. It never gets longer or shorter.
pub struct Image<'a> {
    slot: &'a ImageSlot,
    files: Files<'a>,
    file: Option<File>,
}

const SIZE: u64 = BLOCK as u64;

fn fault(error: Error) -> Fault {
    match error {
        Error::Gone | Error::Changed => Fault::Gone,
        _ => Fault::Damaged,
    }
}

impl Blocks for Image<'_> {
    async fn start(&mut self) -> Result<(), Fault> {
        self.file = None;
        let Name { bytes, length } = self.slot.path.get();
        let path = str::from_utf8(&bytes[..length]).map_err(|_| Fault::Damaged)?;
        let path = Folder::CARD.path(path).map_err(fault)?;
        self.file = Some(self.files.open(path).await.map_err(fault)?);
        Ok(())
    }

    fn count(&self) -> u32 {
        self.file.as_ref().map_or(0, |file| (file.size() / SIZE).min(u32::MAX.into()) as u32)
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        let file = self.file.as_mut().ok_or(Fault::Gone)?;
        let into = into.as_flattened_mut();
        let count = self.files.read(file, u64::from(first) * SIZE, into).await.map_err(fault)?;
        if count < into.len() { Err(Fault::Damaged) } else { Ok(()) }
    }

    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        let count = self.count();
        let file = self.file.as_mut().ok_or(Fault::Gone)?;
        if u64::from(first) + from.len() as u64 > count.into() {
            return Err(Fault::Damaged);
        }
        self.files.write(file, u64::from(first) * SIZE, from.as_flattened()).await.map_err(fault)
    }

    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        for block in first..first.saturating_add(count) {
            self.write(block, &[[0; BLOCK]]).await?;
        }
        Ok(())
    }
}

/// A card, or an image on it. The code of a storage is there once for each kind of blocks, so one that has both has this
/// kind for the two.
pub enum Disk<'a, B> {
    Card(B),
    Image(Image<'a>),
}

impl<B: Blocks> Blocks for Disk<'_, B> {
    async fn start(&mut self) -> Result<(), Fault> {
        match self {
            Self::Card(card) => card.start().await,
            Self::Image(image) => image.start().await,
        }
    }

    fn count(&self) -> u32 {
        match self {
            Self::Card(card) => card.count(),
            Self::Image(image) => image.count(),
        }
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        match self {
            Self::Card(card) => card.read(first, into).await,
            Self::Image(image) => image.read(first, into).await,
        }
    }

    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        match self {
            Self::Card(card) => card.write(first, from).await,
            Self::Image(image) => image.write(first, from).await,
        }
    }

    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        match self {
            Self::Card(card) => card.zero(first, count).await,
            Self::Image(image) => image.zero(first, count).await,
        }
    }
}
