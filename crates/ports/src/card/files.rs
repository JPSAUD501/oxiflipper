// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{ControlFlow, Range};

use oxiflipper_files::{self as text, Line, Part, Piece, Reader, Writer};
use oxiflipper_storage::{Blank, Error, File, Info, Place, Space, System};

use super::ask::{Asked, Kind, Opening, With};
use crate::{Ask, Card, Listed, Missed, Path, ROOM, Stand, Waiting};

/// The files of the card, for one job.
///
/// Dropping any call at any point leaves the card as if it was done or was never made. A call that takes long goes in
/// pieces, and others have the card in between. [`Error::InUse`] is that somebody else has the file for itself, as a
/// computer that it is a disk for, or had the card for too long. Nothing was done then, and it can be asked again.
pub struct Files<'p> {
    card: &'p dyn Card,
}

impl<'p> Files<'p> {
    /// Each [`Card`] serves one of these at a time.
    pub const fn new(card: &'p dyn Card) -> Self {
        Self { card }
    }

    /// The same files, for a part of the job that has them for a while.
    pub const fn again(&mut self) -> Files<'_> {
        Files { card: self.card }
    }

    /// The card that they are on.
    pub const fn slot(&mut self) -> Slot<'_> {
        Slot::new(self.card)
    }

    pub(super) const fn card(&self) -> &'p dyn Card {
        self.card
    }

    /// Nothing stays open, so there is no call to close a file.
    pub const fn open<'a>(&'a mut self, path: Path<'a>) -> Opening<'a> {
        Opening(Asked::new(self.card, Ask::about(Kind::Open, path)))
    }

    /// Makes an empty file, to write to while something goes on. What is known as a whole is better [saved](Self::save).
    /// The folder of the area is made when it is missing.
    pub const fn create<'a>(&'a mut self, path: Path<'a>) -> Opening<'a> {
        Opening(Asked::new(self.card, Ask::about(Kind::Create, path)))
    }

    pub const fn stat<'a>(&'a mut self, path: Path<'a>) -> Waiting<'a, Info> {
        Waiting::new(self.card, Ask::about(Kind::Stat, path))
    }

    /// Goes through a folder, in the order of the card, from a place on. `each` breaks when it has no use for an entry
    /// anymore, and the list then goes on with that same one from the place that this gives. `None` is the end.
    pub async fn list(
        &mut self,
        folder: Path<'_>,
        from: Place,
        mut each: impl FnMut(Listed<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        Waiting::new(self.card, Ask::list(folder, from, &mut each)).await
    }

    /// Reads from a place of a file, and gives how much it was. It is less than there is room for only at the end.
    pub fn read<'a>(&'a mut self, file: &'a mut File, at: u64, into: &'a mut [u8]) -> Waiting<'a, usize> {
        Waiting::new(self.card, Ask::read(file, at, With::Into(into)))
    }

    /// Reads a text line by line, from a place on, until its end or until `each` breaks. It uses the memory of the desk,
    /// so the job only has the room for one line.
    pub async fn read_text<T>(
        &mut self,
        file: &mut File,
        from: text::Place,
        each: impl FnMut(Part<'_>) -> ControlFlow<T>,
    ) -> Result<ControlFlow<T>, Error> {
        read_text(self.card, file, from, each).await
    }

    /// Writes to a place of a file. It can end after a part of the bytes, when the card is pulled out or this is dropped.
    pub fn write<'a>(&'a mut self, file: &'a mut File, at: u64, bytes: &'a [u8]) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::write(file, at, bytes))
    }

    /// Takes away what the file has after this size.
    pub const fn shorten<'a>(&'a mut self, file: &'a mut File, size: u64) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::of(Kind::Shorten, file, size))
    }

    /// Makes a new file that is the image of a disk with nothing on it, for a [`Disk`](crate::Disk). The serial is any number
    /// that another one is not likely to have. A size that no disk has is [`Error::Unknown`]. The disk is called as its
    /// file, as far as that fits, and has no name when a letter of it cannot be in one.
    ///
    /// All of it is written, so a large one takes long: a computer that writes far into it does not have to wait for what is
    /// before that. An error leaves no file. When this is dropped there can be one that is not ready.
    pub async fn create_image(&mut self, path: Path<'_>, size: u64, serial: u32) -> Result<(), Error> {
        let blocks = u32::try_from(size / ROOM as u64).map_err(|_| Error::TooLarge)?;
        let blank = match Blank::new(blocks, label(path), serial) {
            Err(Error::BadName) => Blank::new(blocks, "", serial),
            blank => blank,
        }?;
        let mut file = self.create(path).await?;
        let result = self.lay_image(&mut file, size, &blank).await;
        if result.is_err() {
            // What went wrong first is what the person has to know.
            _ = self.delete(path).await;
        }
        result
    }

    async fn lay_image(&mut self, file: &mut File, size: u64, blank: &Blank) -> Result<(), Error> {
        /// How much of it becomes zeros for one question, so that none has too many parts.
        const STRIDE: u64 = 16 * 1024 * 1024;

        while self.lengthen(file, size).await? < size {}
        // With exFAT that only took the room.
        let mut end = 0;
        while end < size {
            end = size.min(end + STRIDE);
            self.write(file, end - 1, &[0]).await?;
        }
        for (block, bytes) in blank.blocks() {
            self.write(file, u64::from(block) * ROOM as u64, &bytes).await?;
        }
        Ok(())
    }

    /// Makes a file longer, up to this size, and says how long it is now. A call only does a part, so that whoever waits
    /// can see how far it is, and is made again until that is the size. What the file gets reads as zeros. When it is given
    /// up in between, the file stays as long as it is by then.
    ///
    /// On a card with exFAT it is fast, however large the size. With FAT it takes as long as to write all of it.
    pub const fn lengthen<'a>(&'a mut self, file: &'a mut File, size: u64) -> Waiting<'a, u64> {
        Waiting::new(self.card, Ask::of(Kind::Lengthen, file, size))
    }

    /// As [`Slot::space`].
    pub const fn space(&mut self) -> Waiting<'_, Space> {
        Waiting::new(self.card, Ask::new(Kind::Space))
    }

    /// Makes a folder in one that is there. The folder of the area is made when it is missing.
    pub const fn make_folder<'a>(&'a mut self, path: Path<'a>) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::about(Kind::MakeFolder, path))
    }

    /// Deletes a file, or a folder that has nothing in it. The folder of the area is not for a job to delete or to give
    /// another name.
    pub const fn delete<'a>(&'a mut self, path: Path<'a>) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::about(Kind::Delete, path))
    }

    /// Gives a file or folder another name or another place. Nothing may have that name yet.
    pub const fn rename<'a>(&'a mut self, from: Path<'a>, to: Path<'a>) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::move_to(Kind::Rename, from, to))
    }

    /// As [`Files::rename`], for a file that may take the place of another file.
    pub const fn replace<'a>(&'a mut self, from: Path<'a>, to: Path<'a>) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::move_to(Kind::Replace, from, to))
    }

    /// Starts to save a file, new or in the place of the one with this name. That one stays as it is until the new one
    /// is whole. The folder of the area is made when it is missing.
    pub async fn save(&mut self, path: Path<'_>) -> Result<Saving<'_>, Error> {
        Waiting::<()>::new(self.card, Ask::about(Kind::Save, path)).await?;
        Ok(Saving { card: self.card, size: 0 })
    }
}

/// The start of the name of a file, without its ending.
fn label(path: Path<'_>) -> &str {
    const LONGEST: usize = 11;

    let name = path.rest().rsplit('/').next().unwrap_or_default();
    let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
    name.char_indices().nth(LONGEST).and_then(|(end, _)| name.get(..end)).unwrap_or(name)
}

/// Only this little is there again for each thing that somebody looks for in a file.
async fn read_text<T>(
    card: &dyn Card,
    file: &mut File,
    from: text::Place,
    mut each: impl FnMut(Part<'_>) -> ControlFlow<T>,
) -> Result<ControlFlow<T>, Error> {
    let mut flow = ControlFlow::Continue(());
    let mut one = |part: Part<'_>| {
        flow = each(part);
        if flow.is_break() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    };
    read_parts(card, file, from, &mut one).await?;
    Ok(flow)
}

async fn read_parts(
    card: &dyn Card,
    file: &mut File,
    from: text::Place,
    each: &mut dyn FnMut(Part<'_>) -> ControlFlow<()>,
) -> Result<(), Error> {
    let mut reader = Reader::<256>::at(from);
    let mut is_over = false;
    let mut into = |bytes: &mut [u8]| {
        let mut text = &*bytes;
        while !is_over && let Some(part) = reader.next(&mut text) {
            is_over = each(part).is_break();
        }
        // Less than all of it is the end.
        if is_over { 0 } else { bytes.len() }
    };
    Waiting::<()>::new(card, Ask::read(file, from.offset.into(), With::Each(&mut into))).await?;
    if !is_over {
        // It is the last one, whatever comes of it.
        let _ = reader.finish().map(each);
    }
    Ok(())
}

/// A file on its way to the card. It is there whole once it is [finished](Self::finish), and not at all before.
///
/// Until then no other file can be asked for, so a job has at hand what it saves. When this or a call of it is dropped,
/// nothing is saved.
#[must_use = "nothing is saved until it is finished"]
pub struct Saving<'f> {
    card: &'f dyn Card,
    size: u64,
}

impl<'f> Saving<'f> {
    /// The same as [`Files::save`], for plain code that begins what somebody else goes on with.
    pub fn begin(card: &'f dyn Card, here: Stand<'_>, path: Path<'_>) -> Result<Self, Missed> {
        here.ask(card, &mut Ask::about(Kind::Save, path), None)?;
        Ok(Self { card, size: 0 })
    }
}

impl Saving<'_> {
    /// How much there is of it so far, which is also where in the file the next part goes.
    pub const fn size(&self) -> u64 {
        self.size
    }

    pub const fn write<'a>(&'a mut self, bytes: &'a [u8]) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::append(With::From(bytes), Some(&mut self.size)))
    }

    pub async fn write_text<'a>(&mut self, lines: impl IntoIterator<Item = Line<'a>>) -> Result<(), Error> {
        let mut writer = Writer::new(lines);
        self.write_with(&mut |room| writer.fill(room)).await
    }

    /// Asks for one room full after another, and ends with the first one that is not. So nobody else keeps the bytes meanwhile.
    pub fn write_with<'a>(&'a mut self, with: &'a mut dyn FnMut(&mut [u8]) -> usize) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::append(With::Each(with), Some(&mut self.size)))
    }

    /// Copies a part of another file.
    pub fn copy<'a>(&'a mut self, file: &'a mut File, range: Range<u64>) -> Waiting<'a, ()> {
        Waiting::new(self.card, Ask::copy(file, range, Some(&mut self.size)))
    }

    /// Makes a file of what there is until now, as far as it fills clusters of the card. That stays when this is dropped, so it
    /// is for something large in a place where nobody takes the half of it for the whole: what is not kept would stay taken
    /// on a card that is pulled out, and no file would have it.
    pub const fn keep(&mut self) -> Waiting<'_, ()> {
        Waiting::new(self.card, Ask::new(Kind::Keep))
    }

    /// Makes a file again from the one that exists, with what changed in it.
    pub async fn write_pieces<'a>(
        &mut self,
        old: &mut File,
        pieces: &mut impl Iterator<Item = Piece<'a>>,
    ) -> Result<(), Error> {
        for piece in pieces {
            match piece {
                Piece::Old(range) => self.copy(old, range.start.into()..range.end.into()).await?,
                Piece::New(line) => self.write_text([line]).await?,
            }
        }
        Ok(())
    }

    /// Reads from another file on the way.
    pub fn read<'a>(&'a mut self, file: &'a mut File, at: u64, into: &'a mut [u8]) -> Waiting<'a, usize> {
        Waiting::new(self.card, Ask::read(file, at, With::Into(into)))
    }

    /// As [`Files::read_text`], on the way.
    pub async fn read_text<T>(
        &mut self,
        file: &mut File,
        from: text::Place,
        each: impl FnMut(Part<'_>) -> ControlFlow<T>,
    ) -> Result<ControlFlow<T>, Error> {
        read_text(self.card, file, from, each).await
    }

    /// The file is there.
    pub async fn finish(self) -> Result<(), Error> {
        Waiting::new(self.card, Ask::new(Kind::Finish)).await
    }
}

impl Drop for Saving<'_> {
    /// It changes nothing for one that is finished.
    fn drop(&mut self) {
        self.card.give_up();
    }
}

/// The card itself, for whoever looks after it.
pub struct Slot<'p> {
    card: &'p dyn Card,
}

impl<'p> Slot<'p> {
    pub const fn new(card: &'p dyn Card) -> Self {
        Self { card }
    }

    /// Finds the files of the card that is in the slot.
    pub const fn mount(&mut self) -> Waiting<'_, System> {
        Waiting::new(self.card, Ask::new(Kind::Mount))
    }

    /// Completes what goes on, and lets go of the card. Whoever looks after the card on a device mounts it again right
    /// away, so for the person to take it out, that one is asked.
    pub const fn unmount(&mut self) -> Waiting<'_, ()> {
        Waiting::new(self.card, Ask::new(Kind::Unmount))
    }

    /// How large the card is, and how much of it is free. The first time this can take seconds.
    pub const fn space(&mut self) -> Waiting<'_, Space> {
        Waiting::new(self.card, Ask::new(Kind::Space))
    }
}
