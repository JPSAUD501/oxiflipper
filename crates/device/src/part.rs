// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_storage::{Act, Blocks, Error, File, Space, Volume};

use crate::{Failure, Path};

const NAME: usize = 16;
const _: () = assert!(oxiflipper_storage::is_draft(".oxiflip-0.part"));

/// A file that is not whole yet. It is hidden in the root of the card until then, so whatever has its name stays as it
/// is, and a cable that is pulled out leaves no half of a file under it.
#[derive(Clone)]
pub(crate) struct Part {
    /// Several can be on their way, each with its own number.
    number: u8,
    file: File,
}

/// It [is a draft](oxiflipper_storage::is_draft), so one that is left goes when the card comes again.
fn name(number: u8, into: &mut [u8; NAME]) -> &str {
    *into = *b"/.oxiflip-0.part";
    into[10] = b"0123456789abcdef"[usize::from(number & 15)];
    str::from_utf8(into).unwrap_or_default()
}

impl Part {
    /// Finds out first if there can be such a file. When this fails or is dropped, and as long as it is not finished, there
    /// can be a hidden file to [`forget`].
    pub fn create<B: Blocks>(files: &mut Volume<B>, number: u8, target: &Path) -> Result<Self, Failure> {
        target.prepare(files)?;
        // It is given up by the next thing that is asked for.
        files.act(Act::Save(target.on_card())).map_err(to_write)?;
        let mut own = [0; NAME];
        let own = name(number, &mut own);
        match files.delete(own) {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(Self { number, file: files.create(own)? })
    }

    /// How much of it there is.
    pub fn size(&self) -> u64 {
        self.file.size()
    }

    pub fn add<B: Blocks>(&mut self, files: &mut Volume<B>, bytes: &[u8]) -> Result<(), Failure> {
        add(files, &mut self.file, bytes)
    }

    /// Gives it its name, also in the place of another file when it `replaces`.
    pub fn finish<B: Blocks>(&self, files: &mut Volume<B>, target: &Path, replaces: bool) -> Result<(), Failure> {
        let mut own = [0; NAME];
        let own = name(self.number, &mut own);
        if replaces {
            files.replace(own, target.on_card())?;
        } else {
            files.rename(own, target.on_card())?;
        }
        Ok(())
    }
}

/// Deletes the hidden file with this number, if there is one.
pub(crate) fn forget<B: Blocks>(files: &mut Volume<B>, number: u8) {
    // When this fails, the card is gone or worn out, and the next one with this number tries again.
    let _ = files.delete(name(number, &mut [0; NAME]));
}

/// Puts bytes at the end of a file.
pub(crate) fn add<B: Blocks>(files: &mut Volume<B>, file: &mut File, bytes: &[u8]) -> Result<(), Failure> {
    let mut left = bytes;
    while !left.is_empty() {
        let end = file.size();
        let count = files.write(file, end, left)?;
        left = left.get(count.max(1)..).unwrap_or_default();
    }
    Ok(())
}

/// Who reads is told that there is no file where a folder is. Who writes is told that it cannot be done.
fn to_write(error: Error) -> Failure {
    if error == Error::IsAFolder { Failure::Denied } else { error.into() }
}

/// Opens a file to add to it, or makes it.
pub(crate) fn open_or_create<B: Blocks>(files: &mut Volume<B>, path: &Path) -> Result<File, Failure> {
    path.prepare(files)?;
    match files.open(path.on_card()) {
        Err(Error::NotFound) => Ok(files.create(path.on_card())?),
        file => file.map_err(to_write),
    }
}

/// Deletes a file or an empty folder. False when only a part of that is done: then ask again, and others can use the card
/// in between.
pub(crate) fn delete<B: Blocks>(files: &mut Volume<B>, path: &Path) -> Result<bool, Error> {
    files.in_pieces(true);
    let result = files.delete(path.on_card());
    files.in_pieces(false);
    Ok(whole(result)?.is_some())
}

/// None when only a part is counted, as with [`delete`].
pub(crate) fn space<B: Blocks>(files: &mut Volume<B>) -> Result<Option<Space>, Error> {
    files.in_pieces(true);
    let result = files.space();
    files.in_pieces(false);
    whole(result)
}

fn whole<T>(result: Result<T, Error>) -> Result<Option<T>, Error> {
    match result {
        Err(Error::Unfinished) => Ok(None),
        result => result.map(Some),
    }
}
