// SPDX-License-Identifier: GPL-3.0-only

//! The file of the card that was read and not saved. It is a card file like any other, with a name that no list shows.

use oxiflipper_app::Tell;
use oxiflipper_ports::{Files, Saving};
use oxiflipper_rfid::Card;
use oxiflipper_storage::Error;

use super::{Trouble, files_group::write_card, place, read_card};
use crate::{Draft, Found};

const PATH: &str = "/ext/lfrfid/.draft.rfid";

/// Gives the card that waits, if there is one.
pub async fn look(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    match read_card(files, place(PATH)?).await {
        Ok((card, password)) => tell.fact(Found::Card { card, password }).await,
        Err(Trouble::Card(Error::NotFound)) => {}
        Err(trouble) => return Err(trouble),
    }
    Ok(())
}

/// The file has this one from the moment that the answer is finished, and there is no file for none.
pub async fn keep<'f>(draft: Option<Draft>, files: &'f mut Files<'_>) -> Result<Option<Saving<'f>>, Trouble> {
    let path = place(PATH)?;
    let Some(Draft { card, password }) = draft else {
        return match files.delete(path).await {
            Ok(()) | Err(Error::NotFound) => Ok(None),
            Err(error) => Err(error.into()),
        };
    };
    let mut saving = files.save(path).await?;
    write_card(&mut saving, &card, password).await?;
    Ok(Some(saving))
}

/// This card has a file of its own now, so it waits no more. When this does not work it is still offered, and nothing is
/// lost.
pub async fn is_saved(card: &Card, files: &mut Files<'_>) {
    if let Ok(path) = place(PATH)
        && let Ok((draft, _)) = read_card(files, path).await
        && draft == *card
    {
        let _ = files.delete(path).await;
    }
}
