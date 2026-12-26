// SPDX-License-Identifier: GPL-3.0-only

//! What was read or heard and is not saved yet.

use oxiflipper_ports::{Files, Folder};
use oxiflipper_storage::Error;

/// A file where an area keeps it until the person saves it. It is there for as long as something waits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Waiting {
    /// The buttons of a remote that was learned.
    Buttons,
    /// The signals that were heard.
    Heard,
    Recording,
    /// A card of 13.56 MHz.
    Nfc,
    /// One of 125 kHz.
    Rfid,
    ContactKey,
}

impl Waiting {
    pub const ALL: [Self; 6] = [Self::Buttons, Self::Heard, Self::Recording, Self::Nfc, Self::Rfid, Self::ContactKey];

    /// Without the folder of the card.
    pub const fn path(self) -> &'static str {
        match self {
            Self::Buttons => "infrared/.draft.ir",
            Self::Heard => "subghz/.heard",
            Self::Recording => "subghz/.draft.sub",
            Self::Nfc => "nfc/.draft.nfc",
            Self::Rfid => "lfrfid/.draft.rfid",
            Self::ContactKey => "ibutton/.draft.ibtn",
        }
    }
}

/// Looks for all of them in one go, and says which are there, in the order of [`Waiting::ALL`]. Without a card none is.
pub async fn waits(files: &mut Files<'_>) -> Result<[bool; Waiting::ALL.len()], Error> {
    let mut all = [false; Waiting::ALL.len()];
    for (one, is_there) in Waiting::ALL.into_iter().zip(&mut all) {
        *is_there = match files.stat(Folder::CARD.path(one.path())?).await {
            Ok(info) => !info.is_folder && info.size > 0,
            Err(Error::NotFound) => false,
            Err(Error::Gone) => return Ok([false; Waiting::ALL.len()]),
            Err(error) => return Err(error),
        };
    }
    Ok(all)
}
