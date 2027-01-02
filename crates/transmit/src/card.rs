// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_files::{Place, Update};
use oxiflipper_ports::codes::{BinRaw, Codes, Saved, SubReader};
use oxiflipper_ports::{Files, Folder, Path, Saving};
use oxiflipper_storage::{Error, File};

use crate::Trouble;

pub const SIGNALS: Folder = Folder::new("subghz");
/// What nobody gave a name.
pub const AUTOSAVE: Folder = Folder::new("subghz/Autosave");
pub const ASSETS: Folder = Folder::new("subghz/assets");

/// A path as the screens and programs have it, in the innermost of our folders, so that this one is made when it is
/// missing.
pub fn place(path: &str) -> Result<Path<'_>, Error> {
    let rest = path.strip_prefix("/ext/").ok_or(Error::BadName)?;
    for (folder, start) in [(AUTOSAVE, "subghz/Autosave/"), (ASSETS, "subghz/assets/"), (SIGNALS, "subghz/")] {
        if let Some(rest) = rest.strip_prefix(start) {
            return folder.path(rest);
        }
    }
    Folder::CARD.path(rest)
}

/// All that a file says, and the file to read a recording on from. `bits` gets those of an unknown signal, and is none for
/// whoever only wants a code.
pub async fn read(
    files: &mut Files<'_>,
    codes: &dyn Codes,
    path: Path<'_>,
    bits: Option<&mut BinRaw>,
) -> Result<(Saved, File), Trouble> {
    let mut file = files.open(path).await?;
    let mut reader = SubReader::new(bits);
    let flow = files.read_text(&mut file, Place::START, |part| match codes.read(&mut reader, &part) {
        Ok(false) => ControlFlow::Continue(()),
        Ok(true) => ControlFlow::Break(Ok(())),
        Err(error) => {
            let key = Text::of(part.field.map_or("", |field| field.key));
            ControlFlow::Break(Err(Trouble::File { error, key }))
        }
    });
    if let ControlFlow::Break(Err(trouble)) = flow.await? {
        return Err(trouble);
    }
    Ok((codes.finish(&mut reader)?, file))
}

/// Puts what changed into a file. It is there once the answer is finished.
pub async fn update<'f, const COUNT: usize>(
    files: &'f mut Files<'_>,
    path: &str,
    mut update: Update<'_, COUNT>,
) -> Result<Saving<'f>, Trouble> {
    let path = place(path)?;
    let mut file = files.open(path).await?;
    let _: ControlFlow<()> = files
        .read_text(&mut file, Place::START, |part| {
            update.scan(&part);
            ControlFlow::Continue(())
        })
        .await?;
    let mut saving = files.save(path).await?;
    saving.write_pieces(&mut file, &mut update.pieces()).await?;
    Ok(saving)
}
