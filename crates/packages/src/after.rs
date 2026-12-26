// SPDX-License-Identifier: GPL-3.0-only

//! What became of an update, for whoever tells the person, and told once.

use oxiflipper_design::Text;
use oxiflipper_rescue::{POINTER, on_card};
use oxiflipper_storage::Error;
use oxiflipper_update::{Files as _, LAST, Reason, Step};

use crate::{
    ASKED, Last, OnCard, Outcome, Place, describe,
    hand::save,
    last::{LONGEST, fields, last},
};

/// The updater writes [`LAST`] anew each time, so this line of ours is only there once the person knows.
const TOLD: &str = "Told";

/// How the last update ended, when nobody told the person yet. It says so again at each start until [`told`].
///
/// An update that was asked for and never began is told too, as one that failed before it read anything. The updater
/// could not say that, because it did not run.
pub async fn untold(card: &mut OnCard<'_, '_>) -> Result<Option<Last>, Error> {
    let mut was_told = false;
    let is_there = fields(card, LAST, &mut |key, _| was_told |= key == TOLD).await?;
    if is_there && !was_told {
        return last(card).await;
    }
    let Some(place) = waiting(card).await? else { return Ok(None) };
    let name = describe(card, &place).await.ok().and_then(Result::ok).map(|package| package.info);
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let (result, step, reason) = (Outcome::Failed.name(), Step::Package.name(), Reason::Unknown.name());
    let text = Text::<LONGEST>::from_format(format_args!(
        "Filetype: Oxiflipper last update\nVersion: 1\nPackage: {}\nFolder: {folder}\nResult: {result}\nStep: {step}\n\
         Reason: {reason}\n",
        name.as_deref().unwrap_or_default(),
    ));
    save(card, LAST, text.as_str()).await?;
    last(card).await
}

/// The person knows how the last update ended. No update waits after this.
pub async fn told(card: &mut OnCard<'_, '_>) -> Result<(), Error> {
    match card.delete(POINTER).await {
        Ok(()) | Err(Error::NotFound) => {}
        Err(error) => return Err(error),
    }
    let mut file = match card.open(LAST).await {
        Err(Error::NotFound) => return Ok(()),
        file => file?,
    };
    let mut there = [0; LONGEST];
    let count = card.read(&mut file, 0, &mut there).await?;
    // One that is no text says nothing, now or at the next start.
    let Ok(there) = str::from_utf8(&there[..count]).map(str::trim_end) else { return card.delete(LAST).await };
    if there.lines().any(|line| line.starts_with(TOLD)) {
        return Ok(());
    }
    save(card, LAST, Text::<{ LONGEST + 16 }>::from_format(format_args!("{there}\n{TOLD}: yes\n")).as_str()).await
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
