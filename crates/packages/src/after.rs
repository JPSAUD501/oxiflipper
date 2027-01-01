// SPDX-License-Identifier: GPL-3.0-only

//! What became of an update, for whoever tells the person, and told once.

use oxiflipper_design::Text;
use oxiflipper_ports::machine::Chip;
use oxiflipper_rescue::{POINTER, State, on_card};
use oxiflipper_storage::Error;
use oxiflipper_update::{Files as _, LAST, Reason, Step, UNTOLD};
use oxiflipper_updating::ASKED;

use crate::{
    Last, OnCard, Outcome, Place, VERSION,
    hand::save,
    is_file,
    last::{LONGEST, fields, last},
    look::read,
};

/// Whether the new firmware found what the one of before kept on the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Settings {
    Kept,
    /// Something is there that this firmware cannot read, so that is as if it was new.
    Lost,
}

/// How the last update ended, when nobody told the person yet. It says so again at each start until [`told`].
///
/// One that was asked for and that the updater said nothing about is told too. Either it never began, and failed before it
/// read anything, or the card was gone when there was something to say. The journal in the flash knows which.
///
/// No update waits after this. An updater that failed leaves the word for it, and once [`told`] it would be told again.
pub async fn untold(
    card: &mut OnCard<'_, '_>,
    chip: Chip,
    journal: &State,
    settings: Settings,
) -> Result<Option<Last>, Error> {
    let end = end(card, chip, journal, settings).await?;
    if end.is_some() {
        remove(card, POINTER).await?;
    }
    Ok(end)
}

async fn end(
    card: &mut OnCard<'_, '_>,
    chip: Chip,
    journal: &State,
    settings: Settings,
) -> Result<Option<Last>, Error> {
    if is_file(card, UNTOLD).await? {
        let end = last(card, chip).await?;
        let is_whole = end.as_ref().is_some_and(|last| last.result == Some(Outcome::Done) && last.problem.is_none());
        if settings == Settings::Kept || !is_whole {
            return Ok(end);
        }
        // The updater leaves the settings alone, so only the firmware that reads them can say it.
        add(card, format_args!("Step: {}\nReason: {}\n", Step::Restore.name(), Reason::Damaged.name())).await?;
        return last(card, chip).await;
    }
    let Some(Waiting { place, is_from_here }) = waiting(card).await? else { return Ok(None) };
    let name = read(card, &place).await.ok().and_then(Result::ok).map(|(package, _)| package.info);
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let (result, problem) = match journal {
        State::Files(path) if **path == *place.as_str() => {
            (Outcome::WithoutFiles, Some((Step::Files, Reason::CardRead)))
        }
        // The note stays after an update, so the same package can be there from before. Then this is still the firmware
        // that asked.
        State::Trying(path) if **path == *place.as_str() && !is_from_here => (Outcome::Done, None),
        _ => (Outcome::Failed, Some((Step::Package, Reason::Unknown))),
    };
    let (step, reason) = problem.map_or(("", ""), |(step, reason)| (step.name(), reason.name()));
    let text = Text::<LONGEST>::from_format(format_args!(
        "Filetype: Oxiflipper last update\nVersion: 1\nPackage: {}\nFolder: {folder}\nResult: {}\nStep: {step}\n\
         Reason: {reason}\n",
        name.as_deref().unwrap_or_default(),
        result.name(),
    ));
    save(card, LAST, text.as_str()).await?;
    save(card, UNTOLD, "").await?;
    last(card, chip).await
}

/// Adds lines to [`LAST`].
async fn add(card: &mut OnCard<'_, '_>, lines: core::fmt::Arguments<'_>) -> Result<(), Error> {
    let (mut file, mut there) = (card.open(LAST).await?, [0; LONGEST]);
    let count = card.read(&mut file, 0, &mut there).await?;
    let there = str::from_utf8(&there[..count]).unwrap_or_default().trim_end();
    save(card, LAST, Text::<{ LONGEST + 48 }>::from_format(format_args!("{there}\n{lines}")).as_str()).await
}

/// The person knows how the last update ended.
pub async fn told(card: &mut OnCard<'_, '_>) -> Result<(), Error> {
    remove(card, UNTOLD).await
}

async fn remove(card: &mut OnCard<'_, '_>, path: &str) -> Result<(), Error> {
    match card.delete(path).await {
        Err(error) if error != Error::NotFound => Err(error),
        _ => Ok(()),
    }
}

struct Waiting {
    place: Place,
    /// This firmware asked for it, and not the one that was here before.
    is_from_here: bool,
}

/// The package that was asked for and that no updater took off the card. One that another firmware left is not ours to
/// tell of.
async fn waiting(card: &mut OnCard<'_, '_>) -> Result<Option<Waiting>, Error> {
    let mut text = [0; 120];
    let count = match card.open(POINTER).await {
        Err(Error::NotFound) => return Ok(None),
        file => card.read(&mut file?, 0, &mut text).await?,
    };
    let place = str::from_utf8(&text[..count]).ok().and_then(|text| on_card(text.trim_end())).and_then(Place::whole);
    let Some(place) = place else { return Ok(None) };
    let (mut asked, mut is_from_here) = (None, true);
    fields(card, ASKED, &mut |key, value| match key {
        "Folder" => asked = Some(Text::<96>::of(value)),
        "From" => is_from_here = value == VERSION,
        _ => {}
    })
    .await?;
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    Ok(asked.filter(|asked| asked.as_str() == folder).map(|_| Waiting { place, is_from_here }))
}
