// SPDX-License-Identifier: GPL-3.0-only

//! What only the firmware that starts after an update can know of its end.

use oxiflipper_design::Text;
use oxiflipper_rescue::{POINTER, on_card};
use oxiflipper_storage::Error;
use oxiflipper_update::{Files as _, LAST, Reason, Step, UNTOLD};
use oxiflipper_updating::ASKED;

use crate::{
    OnCard, Outcome, Place, describe,
    hand::save,
    is_file,
    last::{LONGEST, ended, fields},
};

/// Whether the new firmware found what the one of before kept on the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Settings {
    Kept,
    /// Something is there that this firmware cannot read, so that is as if it was new.
    Lost,
}

/// Adds to the word of the updater what it could not know, before anybody reads it: that the settings did not come back,
/// or that an update that was asked for here never began. After this no update waits. It is for once in each start, when the
/// card is there and before the screens hear of it.
pub async fn settle(card: &mut OnCard<'_, '_>, settings: Settings) -> Result<(), Error> {
    if is_file(card, UNTOLD).await? {
        let end = ended(card).await?;
        let is_whole = end.is_some_and(|last| last.result == Some(Outcome::Done) && last.problem.is_none());
        if settings == Settings::Lost && is_whole {
            // The updater leaves the settings alone, so only the firmware that reads them can say it.
            let (step, reason) = (Step::Restore.name(), Reason::Damaged.name());
            add(card, format_args!("Step: {step}\nReason: {reason}\n")).await?;
        }
    } else if let Some(place) = waiting(card).await? {
        let name = describe(card, &place, &[0; 128]).await.ok().and_then(Result::ok).map(|(package, _)| package.info);
        let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
        let (result, step, reason) = (Outcome::Failed.name(), Step::Package.name(), Reason::Unknown.name());
        let text = Text::<LONGEST>::from_format(format_args!(
            "Filetype: Oxiflipper last update\nVersion: 1\nPackage: {}\nFolder: {folder}\nResult: {result}\n\
             Step: {step}\nReason: {reason}\n",
            name.as_deref().unwrap_or_default(),
        ));
        save(card, LAST, text.as_str()).await?;
        save(card, UNTOLD, "").await?;
    } else {
        return Ok(());
    }
    match card.delete(POINTER).await {
        Ok(()) | Err(Error::NotFound) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Adds lines to [`LAST`].
async fn add(card: &mut OnCard<'_, '_>, lines: core::fmt::Arguments<'_>) -> Result<(), Error> {
    let (mut file, mut there) = (card.open(LAST).await?, [0; LONGEST]);
    let count = card.read(&mut file, 0, &mut there).await?;
    let there = str::from_utf8(&there[..count]).unwrap_or_default().trim_end();
    save(card, LAST, Text::<{ LONGEST + 48 }>::from_format(format_args!("{there}\n{lines}")).as_str()).await
}

/// The package that was asked for here and that no updater took. One that another firmware left is not ours to tell of.
async fn waiting(card: &mut OnCard<'_, '_>) -> Result<Option<Place>, Error> {
    let mut text = [0; 120];
    let count = match card.open(POINTER).await {
        Err(Error::NotFound) => return Ok(None),
        file => card.read(&mut file?, 0, &mut text).await?,
    };
    let place = str::from_utf8(&text[..count]).ok().and_then(|text| on_card(text.trim_end())).and_then(Place::whole);
    let Some(place) = place else { return Ok(None) };
    let mut asked = None;
    fields(card, ASKED, &mut |key, value| {
        if key == "Folder" {
            asked = Some(Text::<96>::of(value));
        }
    })
    .await?;
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    Ok(asked.filter(|asked| asked.as_str() == folder).map(|_| place))
}
