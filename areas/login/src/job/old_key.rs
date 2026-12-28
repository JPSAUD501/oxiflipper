// SPDX-License-Identifier: GPL-3.0-only

//! The login key that a very old firmware left behind, from before it was kept in `/ext/u2f`.

use oxiflipper_ports::{Folder, Path};
use oxiflipper_storage::Error;
use oxiflipper_u2f::{Card as _, File};

use super::OnCard;

/// What is `/int` for the other firmware.
const INTERNAL: Folder = Folder::new(".int");

fn old_path(file: File) -> Result<Path<'static>, Error> {
    INTERNAL.path(file.old_path().and_then(|path| path.strip_prefix("/int/")).ok_or(Error::NotFound)?)
}

impl OnCard<'_> {
    /// Moves it to where both firmwares look for it, unless there is a key already. Then the old one stays where it is.
    ///
    /// A move is all of it or nothing, so there is a whole key at any moment. The counter goes first: without the key it
    /// is nothing, and a key without its counter would go on from the date.
    pub async fn bring_old_key(&mut self) -> Result<(), Error> {
        if self.has(Self::path(File::Key)?).await? || !self.has(old_path(File::Key)?).await? {
            return Ok(());
        }
        match self.0.make_folder(Self::FOLDER.itself()).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
        if self.has(old_path(File::Counter)?).await? {
            // One that is here counted for a key that is gone.
            self.set_aside(File::Counter).await?;
            self.0.rename(old_path(File::Counter)?, Self::path(File::Counter)?).await?;
        }
        self.0.rename(old_path(File::Key)?, Self::path(File::Key)?).await
    }

    async fn has(&mut self, path: Path<'_>) -> Result<bool, Error> {
        match self.0.stat(path).await {
            Ok(_) => Ok(true),
            Err(Error::NotFound) => Ok(false),
            Err(error) => Err(error),
        }
    }
}
