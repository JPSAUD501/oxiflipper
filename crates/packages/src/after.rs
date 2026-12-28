// SPDX-License-Identifier: GPL-3.0-only

//! What became of an update, for whoever tells the person, and told once.

use oxiflipper_design::Text;
use oxiflipper_ports::machine::Chip;
use oxiflipper_rescue::{POINTER, on_card};
use oxiflipper_storage::Error;
use oxiflipper_update::{Files as _, LAST, Reason, Step, UNTOLD};
use oxiflipper_updating::ASKED;

use crate::{
    Last, OnCard, Outcome, Place,
    hand::save,
    is_file,
    last::{LONGEST, fields, last},
    look::read,
};

/// How the last update ended, when nobody told the person yet. It says so again at each start until [`told`].
///
/// An update that was asked for and never began is told too, as one that failed before it read anything. The updater
/// could not say that, because it did not run.
pub async fn untold(card: &mut OnCard<'_, '_>, chip: Chip) -> Result<Option<Last>, Error> {
    if is_file(card, UNTOLD).await? {
        return last(card, chip).await;
    }
    let Some(place) = waiting(card).await? else { return Ok(None) };
    let name = read(card, &place).await.ok().and_then(Result::ok).map(|(package, _)| package.info);
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let (result, step, reason) = (Outcome::Failed.name(), Step::Package.name(), Reason::Unknown.name());
    let text = Text::<LONGEST>::from_format(format_args!(
        "Filetype: Oxiflipper last update\nVersion: 1\nPackage: {}\nFolder: {folder}\nResult: {result}\nStep: {step}\n\
         Reason: {reason}\n",
        name.as_deref().unwrap_or_default(),
    ));
    save(card, LAST, text.as_str()).await?;
    save(card, UNTOLD, "").await?;
    last(card, chip).await
}

/// The person knows how the last update ended. No update waits after this.
pub async fn told(card: &mut OnCard<'_, '_>) -> Result<(), Error> {
    for path in [POINTER, UNTOLD] {
        match card.delete(path).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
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
