// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_rescue::Path;
use oxiflipper_storage::File;

use crate::{
    Event, Files, Reason, Tar, Unpacker, Workspace,
    files::{HALF, delete_empty, make_folder, make_folders},
    settings::{append, remove},
};

/// Takes the files out of an archive and puts them into a folder, a short piece at a time. It is what a program on a cable
/// asks for, where [`read_archive`](crate::read_archive) is for whoever waits to the end.
///
/// What has the name of a file takes its place once it is whole. A name that leads out of the folder, or that no card can
/// have, ends it. When it is stopped, what is out stays.
pub struct Extracting {
    archive: File,
    at: u64,
    /// What the workspace has of the archive, and what came out of that, as far as nobody took it.
    packed: Range<usize>,
    unpacked: Range<usize>,
    unpacker: Unpacker,
    tar: Tar,
    folder: Path,
    out: Option<(File, Path, u64)>,
    is_at_the_end: bool,
}

/// What came out. The name is so long.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Extracted {
    /// Nothing new yet.
    More,
    File(usize),
    Folder(usize),
    Done,
}

impl Extracting {
    /// The name of the archive says how it is packed. Nothing is written yet.
    pub async fn open<F: Files>(files: &mut F, archive: &str, folder: &str) -> Result<Self, Reason> {
        Ok(Self {
            unpacker: Unpacker::new(archive),
            archive: files.open(archive).await.map_err(Reason::reading)?,
            at: 0,
            packed: 0..0,
            unpacked: 0..0,
            tar: Tar::new(),
            folder: Path::of(&[folder.trim_end_matches('/')]).ok_or(Reason::CardWrite)?,
            out: None,
            is_at_the_end: false,
        })
    }

    /// Does the next piece. `work` is the same each time, and nobody else uses it meanwhile. A file or a folder has its name
    /// in the archive put into `name`, as far as that has room. After an error, or when it was dropped halfway, it cannot
    /// go on.
    pub async fn step<F: Files>(
        &mut self,
        files: &mut F,
        work: &mut Workspace,
        name: &mut [u8],
    ) -> Result<Extracted, Reason> {
        let (input, window, inflate) = work.parts();
        if self.is_at_the_end {
            self.unpacker.finish().and_then(|()| self.tar.finish()).map_err(|_| Reason::Damaged)?;
            remove(files, HALF).await?;
            delete_empty(files, crate::STAGING).await?;
            return Ok(Extracted::Done);
        }
        if self.packed.is_empty() && self.unpacked.is_empty() {
            let count = files.read(&mut self.archive, self.at, input).await.map_err(Reason::reading)?;
            self.at += count as u64;
            self.packed = 0..count;
            self.is_at_the_end = count == 0;
            return Ok(Extracted::More);
        }
        if self.unpacked.is_empty() {
            let mut packed = input.get(self.packed.clone()).unwrap_or_default();
            let from = self.unpacker.place();
            let count = self.unpacker.next(&mut packed, window, inflate).map_err(|_| Reason::Damaged)?.len();
            self.unpacked = from..from + count;
            // What gives nothing took everything.
            self.packed.start = if count == 0 { self.packed.end } else { self.packed.end - packed.len() };
            return Ok(Extracted::More);
        }
        let mut bytes = window.get(self.unpacked.clone()).unwrap_or_default();
        let event = self.tar.next(&mut bytes).map_err(|_| Reason::Damaged)?;
        self.unpacked.start = self.unpacked.end - bytes.len();
        match event {
            None | Some(Event::Folder("")) => {}
            Some(Event::Folder(inside)) => {
                let path = in_folder(&self.folder, inside)?;
                make_folders(files, &path).await?;
                make_folder(files, &path).await?;
                return Ok(Extracted::Folder(put(inside, name)));
            }
            Some(Event::File(inside, _)) => {
                let path = in_folder(&self.folder, inside)?;
                make_folders(files, HALF).await?;
                remove(files, HALF).await?;
                self.out = Some((files.create(HALF).await.map_err(Reason::writing)?, path, 0));
                return Ok(Extracted::File(put(inside, name)));
            }
            Some(Event::Bytes(bytes)) => {
                if let Some((file, _, at)) = &mut self.out {
                    append(files, file, at, bytes).await?;
                }
            }
            Some(Event::End) => {
                if let Some((_, path, _)) = self.out.take() {
                    make_folders(files, &path).await?;
                    files.replace(HALF, &path).await.map_err(Reason::writing)?;
                }
            }
        }
        Ok(Extracted::More)
    }
}

/// The root of the card has no name.
fn in_folder(folder: &str, name: &str) -> Result<Path, Reason> {
    Path::of(&[folder, if folder.is_empty() { "" } else { "/" }, name]).ok_or(Reason::CardWrite)
}

fn put(text: &str, into: &mut [u8]) -> usize {
    let length = text.floor_char_boundary(into.len());
    into.iter_mut().zip(text.as_bytes().iter().take(length)).for_each(|(place, byte)| *place = *byte);
    length
}
