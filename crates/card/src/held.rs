// SPDX-License-Identifier: GPL-3.0-only

use embassy_sync::blocking_mutex::raw::RawMutex;
use oxiflipper_storage::{Act, Error, File, sd::Slot};

use crate::{Keeper, Outside};

/// The one file that somebody can hold.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    Free,
    Taken,
    /// The one who had it is gone, and whoever gets the files next lets it go.
    Over,
}

impl Hold {
    /// Whether one ended since the last time that somebody asked this.
    pub fn is_over(&mut self) -> bool {
        let is_over = *self == Self::Over;
        if is_over {
            *self = Self::Free;
        }
        is_over
    }
}

/// A file that nobody else can open, change, rename or delete until this is dropped, such as a disk that a computer has.
/// Each call takes a turn with the files, so others can use the card in between.
///
/// When the card is pulled out it is over, also if the same card comes back.
pub struct Held<'k, M: RawMutex, S: Slot, O: Outside> {
    keeper: &'k Keeper<M, S, O>,
    file: File,
}

impl<M: RawMutex, S: Slot, O: Outside> Keeper<M, S, O> {
    /// Takes a file for one user alone. One file can be held at a time.
    pub async fn hold(&self, path: &str) -> Result<Held<'_, M, S, O>, Error> {
        let mut files = self.files().await;
        // The storage forgets who holds a file when the card is gone, and that one may not have noticed yet.
        if self.hold.lock(|hold| *hold) != Hold::Free {
            return Err(Error::InUse);
        }
        let mut file = File::NONE;
        files.ask(Act::Hold(path, &mut file)).await?;
        self.hold.lock(|hold| *hold = Hold::Taken);
        Ok(Held { keeper: self, file })
    }
}

impl<M: RawMutex, S: Slot, O: Outside> Held<'_, M, S, O> {
    /// In bytes, as of the last call.
    pub fn size(&self) -> u64 {
        self.file.size()
    }

    /// The file says that it is only for reading.
    pub fn is_read_only(&self) -> bool {
        self.file.is_read_only()
    }

    /// Gives how much there was, which is less than the room only at the end of the file.
    pub async fn read(&mut self, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let mut count = 0;
        self.keeper.files().await.ask(Act::Read(&mut self.file, at, into, &mut count)).await?;
        Ok(count)
    }

    /// Writes all of it, as [`Storage::write_over`](oxiflipper_storage::Storage::write_over) does. It can end after some of
    /// the blocks, when the card is pulled out or this is dropped. When all before it was not written yet, that becomes zeros
    /// first, and the others have the card in between.
    pub async fn write(&mut self, at: u64, bytes: &[u8]) -> Result<(), Error> {
        let (mut at, mut bytes) = (at, bytes);
        while !bytes.is_empty() {
            let mut files = self.keeper.files().await;
            files.in_pieces(true);
            let mut result = Ok(());
            while !bytes.is_empty() && result.is_ok() {
                let mut count = 0;
                result = files.ask(Act::WriteOver(&mut self.file, at, bytes, &mut count)).await;
                at += count as u64;
                bytes = bytes.get(count..).unwrap_or_default();
            }
            if result != Err(Error::Unfinished) {
                result?;
            }
        }
        Ok(())
    }
}

impl<M: RawMutex, S: Slot, O: Outside> Drop for Held<'_, M, S, O> {
    fn drop(&mut self) {
        self.keeper.hold.lock(|hold| *hold = Hold::Over);
    }
}
