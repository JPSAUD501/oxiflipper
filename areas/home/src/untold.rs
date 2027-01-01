// SPDX-License-Identifier: GPL-3.0-only

//! What an update left on the card for the person, until they saw it. Here is only whether there is something, so that a
//! start that has nothing to say brings nothing from the card. [`fresh`](crate::mine) tells it.

use core::ops::ControlFlow;

use oxiflipper_files::Place;
use oxiflipper_ports::{Files, Folder};
use oxiflipper_storage::{Error, File};
use oxiflipper_update::{LAST, PICTURES, Step, UNTOLD};

/// See [`Work::Untold`](crate::Work::Untold).
pub async fn look(files: &mut Files<'_>, is_first: bool) -> Result<bool, Error> {
    if find(files, PICTURES).await?.is_some() {
        return Ok(true);
    }
    if find(files, UNTOLD).await?.is_none() {
        return Ok(false);
    }
    let Some(mut last) = find(files, LAST).await? else { return Ok(false) };
    let (mut is_done, mut has_lost) = (false, false);
    let read = files.read_text(&mut last, Place::START, |part| {
        if let Some(field) = part.field.filter(|_| part.is_first) {
            let value = field.value.beginning().trim();
            match field.key {
                "Result" => is_done = value == "done",
                "Step" => has_lost = Step::named(value) == Some(Step::Restore),
                _ => {}
            }
        }
        ControlFlow::<()>::Continue(())
    });
    let _ = read.await?;
    Ok(!is_first || !is_done || has_lost)
}

/// What was told does not come again.
pub async fn sweep(files: &mut Files<'_>) -> Result<(), Error> {
    for path in [UNTOLD, PICTURES] {
        match files.delete(Folder::CARD.path(path)?).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub async fn find(files: &mut Files<'_>, path: &str) -> Result<Option<File>, Error> {
    match files.open(Folder::CARD.path(path)?).await {
        Ok(file) => Ok(Some(file)),
        Err(Error::NotFound | Error::NotAFolder | Error::IsAFolder) => Ok(None),
        Err(error) => Err(error),
    }
}
