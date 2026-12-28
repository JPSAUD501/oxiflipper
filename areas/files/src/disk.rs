// SPDX-License-Identifier: GPL-3.0-only

//! A disk image, which is a card of its own in a file. A path goes on inside of an image as in a folder:
//! "/ext/old.img/notes.txt". An image is open for one work at a time and closed with it, so nothing of it is left to write
//! when the person takes the card out.

use core::{
    cell::RefCell,
    future::{Future as _, poll_fn},
    pin::pin,
    task::{Context, Poll},
};

use oxiflipper_design::Line;
use oxiflipper_ports::{self as ports, Clock, DeskWith, Files, Path, Sheet, Slot, serve};
use oxiflipper_storage::{BLOCK, Block, Blocks, Error, Fault, File, Stamp, Storage};

use crate::CARD;

/// The path that something has in an image, or on the card when there is none.
pub fn inside(image: Option<&str>, path: &str) -> Line {
    match image.and_then(|image| path.strip_prefix(image)) {
        Some(rest) => Line::from_format(format_args!("{CARD}{rest}")),
        None => Line::of(path),
    }
}

/// The path that everybody else knows it by. There is none when it is too long.
pub fn known(image: Option<&str>, path: &str) -> Option<Line> {
    let Some(image) = image else { return Line::whole(path) };
    let rest = path.strip_prefix(CARD).unwrap_or(path);
    let known = Line::from_format(format_args!("{image}{rest}"));
    (known.as_str().len() == image.len() + rest.len()).then_some(known)
}

/// Opens an image, does something with it, and closes it with all that was written.
pub async fn open<T, E: From<Error>>(
    card: &dyn ports::Card,
    clock: &dyn Clock,
    image: &str,
    work: impl AsyncFnOnce(&dyn ports::Card) -> Result<T, E>,
) -> Result<T, E> {
    let storage = RefCell::new(Storage::new(Image { files: Files::new(card), path: image, file: None }));
    let sheet = Sheet::new();
    let (desk, clock) = (DeskWith::new(), Still(clock));
    let desks = [&desk];
    let mut served = pin!(serve(async || storage.borrow_mut(), &desks, &sheet, &clock));
    let mut done = pin!(async {
        let mut slot = Slot::new(&desk);
        slot.mount().await?;
        let done = work(&desk).await;
        let closed = slot.unmount().await;
        done.and_then(|done| closed.map(|()| done).map_err(E::from))
    });
    poll_fn(|cx| {
        if let Poll::Ready(done) = done.as_mut().poll(cx) {
            return Poll::Ready(done);
        }
        let _ = served.as_mut().poll(cx);
        Poll::Pending
    })
    .await
}

/// The blocks of a disk image. It never gets longer or shorter.
struct Image<'a> {
    files: Files<'a>,
    path: &'a str,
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
        let path = Path::named(self.path).map_err(fault)?;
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

/// The time, without a moment that ever comes. The one who serves an image would otherwise tidy it up by itself after a
/// while, and ask the card at the same time as the work.
struct Still<'a>(&'a dyn Clock);

impl Clock for Still<'_> {
    fn now(&self) -> u64 {
        self.0.now()
    }

    fn date(&self) -> Stamp {
        self.0.date()
    }

    fn poll_until(&self, _: &mut Context<'_>, _: u64) -> Poll<()> {
        Poll::Pending
    }
}
