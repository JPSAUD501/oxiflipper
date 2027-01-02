// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_archive::Tar;
use oxiflipper_rescue::Path;
use oxiflipper_storage::{Error, File};

use crate::{
    Event, Files, Reason, Unpacker, Workspace,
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
    /// None when none is open.
    archive: Option<File>,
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

impl Default for Extraction {
    fn default() -> Self {
        Self::new()
    }
}

impl Extraction {
    /// With no archive yet. It has two kilobytes, so it is made where it stays, and [`open`](Self::open) begins with one.
    pub fn new() -> Self {
        Self {
            archive: None,
            at: 0,
            unpacker: Unpacker::new(""),
            tar: Tar::new(),
            packed: 0..0,
            plain: 0..0,
            folder: Path::EMPTY,
            path: Path::EMPTY,
            half: None,
            next: Next::Look,
        }
    }

    /// Reads how it begins, which says whether it is an archive. Both paths are from the root of the card, and the name
    /// of the archive says how it is packed. What was open before is not any more.
    #[inline(never)]
    pub fn open(
        &mut self,
        files: &mut dyn Files,
        archive: &str,
        folder: &str,
        work: &mut Workspace,
    ) -> Result<(), Reason> {
        let archive = archive.trim_start_matches('/');
        (self.archive, self.half, self.next, self.at) = (None, None, Next::Look, 0);
        (self.packed, self.plain) = (0..0, 0..0);
        self.unpacker.begin(archive);
        self.tar = Tar::new();
        self.folder = Path::of(&[folder.trim_start_matches('/')]).ok_or(Reason::CardWrite)?;
        self.archive = Some(files.open(archive).map_err(Reason::reading)?);
        while self.plain.is_empty() {
            if !self.read(files, work).inspect_err(|_| self.archive = None)? {
                self.archive = None;
                return Err(Reason::Damaged);
            }
        }
        Ok(())
    }

    /// Does the next piece.
    pub fn step(&mut self, files: &mut dyn Files, work: &mut Workspace) -> Result<Found<'_>, Reason> {
        match self.next {
            Next::Look => return self.look(files, work),
            Next::MakeFolder => {
                make_folders(files, &self.path)?;
                make_folder(files, &self.path)?;
            }
            Next::Create => self.create(files)?,
            Next::Write(left) => {
                let mut count = left;
                if let Some((file, at)) = &mut self.half {
                    let bytes = &work.window()[self.plain.start..][..left];
                    count = files.write(file, *at, bytes).map_err(Reason::writing)?;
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
            Next::PutInPlace => self.put_in_place(files)?,
        }
        self.next = Next::Look;
        Ok(Found::Nothing)
    }

    #[inline(never)]
    fn create(&mut self, files: &mut dyn Files) -> Result<(), Reason> {
        let half = inside(&self.folder, HALF)?;
        make_folders(files, &half)?;
        make_folders(files, &self.path)?;
        remove(files, &half)?;
        self.half = Some((files.create(&half).map_err(Reason::writing)?, 0));
        Ok(())
    }

    #[inline(never)]
    fn put_in_place(&mut self, files: &mut dyn Files) -> Result<(), Reason> {
        match files.replace(&inside(&self.folder, HALF)?, &self.path) {
            // It was dropped right after it was done.
            Err(Error::NotFound) if files.stat(&self.path).is_ok() => {}
            result => result.map_err(Reason::writing)?,
        }
        self.half = None;
        Ok(())
    }

    /// Nothing more is wanted. What is out stays, and a file that is not whole goes.
    #[inline(never)]
    pub fn stop(&mut self, files: &mut dyn Files) -> Result<(), Reason> {
        if self.half.is_some() {
            remove(files, &inside(&self.folder, HALF)?)?;
            self.half = None;
        }
        Ok(())
    }

    #[inline(never)]
    fn look(&mut self, files: &mut dyn Files, work: &mut Workspace) -> Result<Found<'_>, Reason> {
        if self.plain.is_empty() {
            if self.read(files, work)? {
                return Ok(Found::Nothing);
            }
            self.unpacker.finish().and_then(|()| self.tar.finish()).map_err(|_| Reason::Damaged)?;
            return Ok(Found::End);
        }
        let mut left = &work.window()[self.plain.clone()];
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
    fn read(&mut self, files: &mut dyn Files, work: &mut Workspace) -> Result<bool, Reason> {
        let (input, window) = work.parts();
        let mut packed = &input[self.packed.clone()];
        let plain = self.unpacker.step(&mut packed, window).map_err(|_| Reason::Damaged)?;
        self.packed.start = self.packed.end - packed.len();
        if !plain.is_empty() {
            self.plain = plain;
            return Ok(true);
        }
        let archive = self.archive.as_mut().ok_or(Reason::CardRead)?;
        let count = files.read(archive, self.at, input).map_err(Reason::reading)?;
        self.at += count as u64;
        self.packed = 0..count;
        Ok(count > 0)
    }
}

fn inside(folder: &str, name: &str) -> Result<Path, Reason> {
    Path::of(&[folder, if folder.is_empty() { "" } else { "/" }, name]).ok_or(Reason::CardWrite)
}
