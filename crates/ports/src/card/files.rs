// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::ops::{ControlFlow, Range};

use oxiflipper_files::{self as text, Line, Part, Piece, Reader, Writer};
use oxiflipper_storage::{Blank, Error, File, Info, Place, Space, System};

use crate::{Answer, Ask, Card, Folder, Listed, Path, ROOM};

/// An answer that belongs to another question. No [`Card`] gives one.
pub(super) const MIXED_UP: Error = Error::Corrupt;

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

    pub(super) const fn card(&self) -> &'p dyn Card {
        self.card
    }

    /// The card that they are on.
    pub const fn slot(&mut self) -> Slot<'_> {
        Slot::new(self.card)
    }

    async fn ask(&mut self, ask: Ask<'_>) -> Result<Answer, Error> {
        let mut ask = ask;
        wait(self.card, &mut ask).await
    }

    /// Nothing stays open, so there is no call to close a file.
    pub async fn open(&mut self, path: Path<'_>) -> Result<File, Error> {
        match self.ask(Ask::Open(path)).await? {
            Answer::File(file) => Ok(file),
            _ => Err(MIXED_UP),
        }
    }

    /// Makes an empty file, to write to while something goes on. What is known as a whole is better [saved](Self::save).
    pub async fn create(&mut self, path: Path<'_>) -> Result<File, Error> {
        let mut answer = self.ask(Ask::Create(path)).await;
        if answer.as_ref().is_err_and(|error| *error == Error::NotFound) {
            self.make(path.folder()).await?;
            answer = self.ask(Ask::Create(path)).await;
        }
        match answer? {
            Answer::File(file) => Ok(file),
            _ => Err(MIXED_UP),
        }
    }

    pub async fn stat(&mut self, path: Path<'_>) -> Result<Info, Error> {
        match self.ask(Ask::Stat(path)).await? {
            Answer::Info(info) => Ok(info),
            _ => Err(MIXED_UP),
        }
    }

    /// Goes through a folder, in the order of the card, from a place on. `each` breaks when it has no use for an entry
    /// anymore, and the list then goes on with that same one from the place that this gives. `None` is the end.
    pub async fn list(
        &mut self,
        folder: Path<'_>,
        from: Place,
        mut each: impl FnMut(Listed<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        let mut from = from;
        loop {
            let mut is_over = false;
            let mut one = |listed: Listed<'_>| {
                let flow = each(listed);
                is_over = flow.is_break();
                flow
            };
            let Answer::Next(next) = self.ask(Ask::List { folder, from, each: &mut one }).await? else {
                return Err(MIXED_UP);
            };
            match next {
                Some(place) if !is_over => from = place,
                next => return Ok(next),
            }
        }
    }

    /// Reads from a place of a file, and gives how much it was. It is less than there is room for only at the end.
    pub async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        read(self.card, file, at, into).await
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
    pub async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<(), Error> {
        for (piece, bytes) in bytes.chunks(ROOM).enumerate() {
            let at = at.checked_add((piece * ROOM) as u64).ok_or(Error::TooLarge)?;
            self.ask(Ask::Write { file, at, fill: &mut |room| copy(bytes, room) }).await?;
        }
        Ok(())
    }

    /// Takes away what the file has after this size.
    pub async fn shorten(&mut self, file: &mut File, size: u64) -> Result<(), Error> {
        self.ask(Ask::Shorten { file, size }).await.map(drop)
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
    pub async fn lengthen(&mut self, file: &mut File, size: u64) -> Result<u64, Error> {
        self.ask(Ask::Lengthen { file, size }).await?;
        Ok(file.size())
    }

    /// As [`Slot::space`].
    pub async fn space(&mut self) -> Result<Space, Error> {
        Slot::new(self.card).space().await
    }

    /// Makes a folder in one that is there. The folder of the area is made when it is missing.
    pub async fn make_folder(&mut self, path: Path<'_>) -> Result<(), Error> {
        let answer = self.ask(Ask::MakeFolder(path)).await;
        if answer.as_ref().is_err_and(|error| *error == Error::NotFound) {
            self.make(path.folder()).await?;
            return self.ask(Ask::MakeFolder(path)).await.map(drop);
        }
        answer.map(drop)
    }

    async fn make(&mut self, folder: Folder) -> Result<(), Error> {
        for folder in folder.way() {
            match self.ask(Ask::MakeFolder(folder.itself())).await {
                Ok(_) | Err(Error::Exists) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Deletes a file, or a folder that has nothing in it.
    pub async fn delete(&mut self, path: Path<'_>) -> Result<(), Error> {
        named(path)?;
        self.ask(Ask::Delete(path)).await.map(drop)
    }

    /// Gives a file or folder another name or another place. Nothing may have that name yet.
    pub async fn rename(&mut self, from: Path<'_>, to: Path<'_>) -> Result<(), Error> {
        named(from)?;
        self.ask(Ask::Rename { from, to }).await.map(drop)
    }

    /// As [`Files::rename`], for a file that may take the place of another file.
    pub async fn replace(&mut self, from: Path<'_>, to: Path<'_>) -> Result<(), Error> {
        named(from)?;
        self.ask(Ask::Replace { from, to }).await.map(drop)
    }

    /// Starts to save a file, new or in the place of the one with this name. That one stays as it is until the new one
    /// is whole. The folder of the area is made when it is missing.
    pub async fn save(&mut self, path: Path<'_>) -> Result<Saving<'_>, Error> {
        let mut answer = self.ask(Ask::Save(path)).await;
        if answer.as_ref().is_err_and(|error| *error == Error::NotFound) {
            self.make(path.folder()).await?;
            answer = self.ask(Ask::Save(path)).await;
        }
        answer?;
        Ok(Saving { card: self.card, size: 0, is_over: false })
    }
}

/// The folder of the area is not for a job to delete or to give another name.
pub(super) fn named(path: Path<'_>) -> Result<(), Error> {
    if path.rest().is_empty() { Err(Error::Protected) } else { Ok(()) }
}

/// The start of the name of a file, without its ending.
fn label(path: Path<'_>) -> &str {
    const LONGEST: usize = 11;

    let name = path.rest().rsplit('/').next().unwrap_or_default();
    let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
    name.char_indices().nth(LONGEST).map_or(name, |(end, _)| &name[..end])
}

pub(super) fn copy(bytes: &[u8], room: &mut [u8]) -> usize {
    room.iter_mut().zip(bytes).map(|(place, byte)| *place = *byte).count()
}

async fn read(card: &dyn Card, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
    let mut done = 0;
    while let room = into.len() - done
        && room > 0
    {
        let place = at.checked_add(done as u64).ok_or(Error::TooLarge)?;
        let mut keep = |bytes: &[u8]| done += copy(bytes, into.get_mut(done..).unwrap_or_default());
        let Answer::Count(count) = wait(card, &mut Ask::Read { file, at: place, room, into: &mut keep }).await? else {
            return Err(MIXED_UP);
        };
        if count == 0 {
            break;
        }
    }
    Ok(done)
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
    let mut at = u64::from(from.offset);
    loop {
        let mut flow = ControlFlow::Continue(());
        let mut into = |mut bytes: &[u8]| {
            while flow.is_continue()
                && let Some(part) = reader.next(&mut bytes)
            {
                flow = each(part);
            }
        };
        let Answer::Count(count) = wait(card, &mut Ask::Read { file, at, room: ROOM, into: &mut into }).await? else {
            return Err(MIXED_UP);
        };
        if flow.is_break() {
            return Ok(());
        }
        if count == 0 {
            // It is the last one, whatever comes of it.
            let _ = reader.finish().map(each);
            return Ok(());
        }
        at += count as u64;
    }
}

/// Waits for the answer, and takes the question back when this is dropped.
pub(super) async fn wait(card: &dyn Card, ask: &mut Ask<'_>) -> Result<Answer, Error> {
    struct Waiting<'c>(Option<&'c dyn Card>);
    impl Drop for Waiting<'_> {
        fn drop(&mut self) {
            if let Some(card) = self.0 {
                card.give_up();
            }
        }
    }

    let mut waiting = Waiting(Some(card));
    let answer = poll_fn(|cx| card.poll_ask(cx, ask)).await;
    waiting.0 = None;
    answer
}

/// A file on its way to the card. It is there whole once it is [finished](Self::finish), and not at all before.
///
/// Until then no other file can be asked for, so a job has at hand what it saves. When this or a call of it is dropped,
/// nothing is saved.
#[must_use = "nothing is saved until it is finished"]
pub struct Saving<'f> {
    card: &'f dyn Card,
    size: u64,
    is_over: bool,
}

impl Saving<'_> {
    /// How much there is of it so far, which is also where in the file the next part goes.
    pub const fn size(&self) -> u64 {
        self.size
    }

    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        for bytes in bytes.chunks(ROOM) {
            wait(self.card, &mut Ask::Append(&mut |room| copy(bytes, room))).await?;
            self.size += bytes.len() as u64;
        }
        Ok(())
    }

    pub async fn write_text<'a>(&mut self, lines: impl IntoIterator<Item = Line<'a>>) -> Result<(), Error> {
        let mut writer = Writer::new(lines);
        self.write_filled(&mut |room| writer.fill(room)).await
    }

    /// It ends with the first room that is not full.
    async fn write_filled(&mut self, with: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Error> {
        loop {
            let mut count = 0;
            let mut fill = |room: &mut [u8]| {
                count = with(room);
                count
            };
            wait(self.card, &mut Ask::Append(&mut fill)).await?;
            self.size += count as u64;
            if count < ROOM {
                return Ok(());
            }
        }
    }

    /// Copies a part of another file.
    pub async fn copy(&mut self, file: &mut File, range: Range<u64>) -> Result<(), Error> {
        let length = range.end.saturating_sub(range.start);
        wait(self.card, &mut Ask::Copy { file, range }).await?;
        self.size += length;
        Ok(())
    }

    /// Makes a file of what there is until now, as far as it fills clusters of the card. That stays when this is dropped, so it
    /// is for something large in a place where nobody takes the half of it for the whole: what is not kept would stay taken
    /// on a card that is pulled out, and no file would have it.
    pub async fn keep(&mut self) -> Result<(), Error> {
        wait(self.card, &mut Ask::Keep).await.map(drop)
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
    pub async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        read(self.card, file, at, into).await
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
    pub async fn finish(mut self) -> Result<(), Error> {
        let answer = wait(self.card, &mut Ask::Finish).await;
        self.is_over = true;
        answer.map(drop)
    }
}

impl Drop for Saving<'_> {
    fn drop(&mut self) {
        if !self.is_over {
            self.card.give_up();
        }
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
    pub async fn mount(&mut self) -> Result<System, Error> {
        match wait(self.card, &mut Ask::Mount).await? {
            Answer::System(system) => Ok(system),
            _ => Err(MIXED_UP),
        }
    }

    /// Completes what goes on, and lets go of the card. Whoever looks after the card on a device mounts it again right
    /// away, so for the person to take it out, that one is asked.
    pub async fn unmount(&mut self) -> Result<(), Error> {
        wait(self.card, &mut Ask::Unmount).await.map(drop)
    }

    /// How large the card is, and how much of it is free. The first time this can take seconds.
    pub async fn space(&mut self) -> Result<Space, Error> {
        match wait(self.card, &mut Ask::Space).await? {
            Answer::Space(space) => Ok(space),
            _ => Err(MIXED_UP),
        }
    }
}
