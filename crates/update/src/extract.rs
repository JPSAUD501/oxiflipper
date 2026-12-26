// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_rescue::Path;
use oxiflipper_storage::{Error, File};

use crate::{
    Event, Files, Reason, Tar, Unpacker, Workspace,
    files::{make_folder, make_folders},
    settings::remove,
};

/// Where a file waits until it is whole, in the folder that all of it goes to.
const HALF: &str = ".unpacking";

/// Takes the files out of any archive, in short pieces, so that whoever has the card lends it for a moment at a time.
///
/// A piece that was dropped where it waits is only done again. A file is there once it is whole, and takes the place of the
/// one with its name.
pub struct Extraction {
    archive: File,
    /// How much of it was read.
    at: u64,
    unpacker: Unpacker,
    tar: Tar,
    /// What was read and is not unpacked, in the input of the workspace.
    packed: Range<usize>,
    /// What is unpacked and has no place yet, in its window.
    plain: Range<usize>,
    /// Where all of it goes. Empty for the whole card.
    folder: Path,
    /// What came last, with the folder before it.
    path: Path,
    half: Option<(File, u64)>,
    next: Next,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    /// To see what comes.
    Look,
    MakeFolder,
    Create,
    /// So much of what is unpacked goes to the file.
    Write(usize),
    PutInPlace,
}

/// What a piece found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found<'a> {
    Nothing,
    /// The name of what comes next. It is made with the next piece, so whoever does not like it can stop here.
    Folder(&'a str),
    File(&'a str),
    /// That was all.
    End,
}

impl Extraction {
    /// Reads how it begins, which says whether it is an archive. Both paths are from the root of the card, and the name
    /// of the archive says how it is packed.
    pub async fn new<F: Files>(
        files: &mut F,
        archive: &str,
        folder: &str,
        work: &mut Workspace,
    ) -> Result<Self, Reason> {
        let archive = archive.trim_start_matches('/');
        let mut new = Self {
            archive: files.open(archive).await.map_err(Reason::reading)?,
            at: 0,
            unpacker: Unpacker::new(archive),
            tar: Tar::new(),
            packed: 0..0,
            plain: 0..0,
            folder: Path::of(&[folder.trim_start_matches('/')]).ok_or(Reason::CardWrite)?,
            path: Path::EMPTY,
            half: None,
            next: Next::Look,
        };
        while new.plain.is_empty() {
            if !new.read(files, work).await? {
                return Err(Reason::Damaged);
            }
        }
        Ok(new)
    }

    /// Does the next piece.
    pub async fn step<F: Files>(&mut self, files: &mut F, work: &mut Workspace) -> Result<Found<'_>, Reason> {
        match self.next {
            Next::Look => return self.look(files, work).await,
            Next::MakeFolder => {
                make_folders(files, &self.path).await?;
                make_folder(files, &self.path).await?;
            }
            Next::Create => {
                let half = inside(&self.folder, HALF)?;
                make_folders(files, &half).await?;
                make_folders(files, &self.path).await?;
                remove(files, &half).await?;
                self.half = Some((files.create(&half).await.map_err(Reason::writing)?, 0));
            }
            Next::Write(left) => {
                let (_, window, _) = work.parts();
                let mut count = left;
                if let Some((file, at)) = &mut self.half {
                    let bytes = &window[self.plain.start..][..left];
                    count = files.write(file, *at, bytes).await.map_err(Reason::writing)?;
                    if count == 0 {
                        return Err(Reason::NoRoom(0));
                    }
                    *at += count as u64;
                }
                self.plain.start += count;
                if count < left {
                    self.next = Next::Write(left - count);
                    return Ok(Found::Nothing);
                }
            }
            Next::PutInPlace => {
                match files.replace(&inside(&self.folder, HALF)?, &self.path).await {
                    // It was dropped right after it was done.
                    Err(Error::NotFound) if files.stat(&self.path).await.is_ok() => {}
                    result => result.map_err(Reason::writing)?,
                }
                self.half = None;
            }
        }
        self.next = Next::Look;
        Ok(Found::Nothing)
    }

    /// Nothing more is wanted. What is out stays, and a file that is not whole goes.
    pub async fn stop<F: Files>(&mut self, files: &mut F) -> Result<(), Reason> {
        if self.half.is_some() {
            remove(files, &inside(&self.folder, HALF)?).await?;
            self.half = None;
        }
        Ok(())
    }

    async fn look<F: Files>(&mut self, files: &mut F, work: &mut Workspace) -> Result<Found<'_>, Reason> {
        if self.plain.is_empty() {
            if self.read(files, work).await? {
                return Ok(Found::Nothing);
            }
            self.unpacker.finish().and_then(|()| self.tar.finish()).map_err(|_| Reason::Damaged)?;
            return Ok(Found::End);
        }
        let (_, window, _) = work.parts();
        let mut left = &window[self.plain.clone()];
        let before = left.len();
        let event = self.tar.next(&mut left).map_err(|_| Reason::Damaged)?;
        let taken = before - left.len();
        self.next = match event {
            Some(Event::Bytes(_)) => {
                // They are taken once they are on the card.
                self.next = Next::Write(taken);
                return Ok(Found::Nothing);
            }
            Some(Event::Folder("")) | None => Next::Look,
            Some(Event::End) => Next::PutInPlace,
            Some(Event::Folder(name)) => {
                self.path = inside(&self.folder, name)?;
                Next::MakeFolder
            }
            Some(Event::File(name, _)) => {
                self.path = inside(&self.folder, name)?;
                Next::Create
            }
        };
        self.plain.start += taken;
        let name = self.path.get(self.folder.len()..).unwrap_or_default().trim_start_matches('/');
        Ok(match self.next {
            Next::MakeFolder => Found::Folder(name),
            Next::Create => Found::File(name),
            _ => Found::Nothing,
        })
    }

    /// Unpacks what comes next, or reads more of the archive. False when there is no more.
    async fn read<F: Files>(&mut self, files: &mut F, work: &mut Workspace) -> Result<bool, Reason> {
        let (input, window, inflate) = work.parts();
        let mut packed = &input[self.packed.clone()];
        let from = self.unpacker.place();
        let count = self.unpacker.next(&mut packed, window, inflate).map_err(|_| Reason::Damaged)?.len();
        self.packed.start = self.packed.end - packed.len();
        if count > 0 {
            self.plain = from..from + count;
            return Ok(true);
        }
        let count = files.read(&mut self.archive, self.at, input).await.map_err(Reason::reading)?;
        self.at += count as u64;
        self.packed = 0..count;
        Ok(count > 0)
    }
}

fn inside(folder: &str, name: &str) -> Result<Path, Reason> {
    Path::of(&[folder, if folder.is_empty() { "" } else { "/" }, name]).ok_or(Reason::CardWrite)
}
