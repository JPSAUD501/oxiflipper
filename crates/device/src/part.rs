// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_storage::{Blocks, Error, File, Space, Storage};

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
    pub async fn create<B: Blocks>(storage: &mut Storage<B>, number: u8, target: &Path) -> Result<Self, Failure> {
        target.prepare(storage).await?;
        drop(storage.save(target.on_card()).await.map_err(to_write)?);
        let mut own = [0; NAME];
        let own = name(number, &mut own);
        match storage.delete(own).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(Self { number, file: storage.create(own).await? })
    }

    /// How much of it there is.
    pub fn size(&self) -> u64 {
        self.file.size()
    }

    pub async fn add<B: Blocks>(&mut self, storage: &mut Storage<B>, bytes: &[u8]) -> Result<(), Failure> {
        add(storage, &mut self.file, bytes).await
    }

    /// Gives it its name, also in the place of another file when it `replaces`.
    pub async fn finish<B: Blocks>(
        &self,
        storage: &mut Storage<B>,
        target: &Path,
        replaces: bool,
    ) -> Result<(), Failure> {
        let mut own = [0; NAME];
        let own = name(self.number, &mut own);
        if replaces {
            storage.replace(own, target.on_card()).await?;
        } else {
            storage.rename(own, target.on_card()).await?;
        }
        Ok(())
    }
}

/// Deletes the hidden file with this number, if there is one.
pub(crate) async fn forget<B: Blocks>(storage: &mut Storage<B>, number: u8) {
    // When this fails, the card is gone or worn out, and the next one with this number tries again.
    let _ = storage.delete(name(number, &mut [0; NAME])).await;
}

/// Puts bytes at the end of a file.
pub(crate) async fn add<B: Blocks>(storage: &mut Storage<B>, file: &mut File, bytes: &[u8]) -> Result<(), Failure> {
    let mut left = bytes;
    while !left.is_empty() {
        let end = file.size();
        let count = storage.write(file, end, left).await?;
        left = left.get(count.max(1)..).unwrap_or_default();
    }
    Ok(())
}

/// Who reads is told that there is no file where a folder is. Who writes is told that it cannot be done.
fn to_write(error: Error) -> Failure {
    if error == Error::IsAFolder { Failure::Denied } else { error.into() }
}

/// Opens a file to add to it, or makes it.
pub(crate) async fn open_or_create<B: Blocks>(storage: &mut Storage<B>, path: &Path) -> Result<File, Failure> {
    path.prepare(storage).await?;
    match storage.open(path.on_card()).await {
        Err(Error::NotFound) => Ok(storage.create(path.on_card()).await?),
        file => file.map_err(to_write),
    }
}

/// Deletes a file or an empty folder. False when only a part of that is done: then ask again, and others can use the card
/// in between.
pub(crate) async fn delete<B: Blocks>(storage: &mut Storage<B>, path: &Path) -> Result<bool, Error> {
    storage.in_pieces(true);
    let result = storage.delete(path.on_card()).await;
    storage.in_pieces(false);
    Ok(whole(result)?.is_some())
}

/// None when only a part is counted, as with [`delete`].
pub(crate) async fn space<B: Blocks>(storage: &mut Storage<B>) -> Result<Option<Space>, Error> {
    storage.in_pieces(true);
    let result = storage.space().await;
    storage.in_pieces(false);
    whole(result)
}

fn whole<T>(result: Result<T, Error>) -> Result<Option<T>, Error> {
    match result {
        Err(Error::Unfinished) => Ok(None),
        result => result.map(Some),
    }
}
