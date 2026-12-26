// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_ports::{Card, Charge, Clock};
use oxiflipper_rescue::POINTER;
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_update::{Files as _, Reason};

use crate::{ASKED, OnCard, Place, VERSION, path};

/// With less than this many percent and no cable the power could end in the middle.
const ENOUGH: u8 = 30;
/// Long enough for the last picture to get to the display, which keeps it over the restart.
const LAST_PICTURE: u64 = 500;
/// A device that is still here after this did not start again.
const RESTART: u64 = 5_000;

/// Whether an update has to wait for a cable.
pub fn is_too_low(charge: Charge) -> bool {
    !charge.is_charging && charge.percent.is_some_and(|percent| percent < ENOUGH)
}

/// What nobody knows any more after the restart.
#[derive(Clone, Copy, Debug)]
pub struct Word<'a> {
    pub date: Stamp,
    pub by_program: bool,
    /// The screen that the person was on their way to when the parts were not there, or "parts" when it was none. It is
    /// nothing for an update.
    pub wants: Option<&'a str>,
}

/// Writes down which package it is, for the updater, and who asked for it, for the screens after it.
pub async fn leave_word(card: &mut OnCard<'_, '_>, place: &Place, word: Word<'_>) -> Result<(), Reason> {
    let failed = |_: Error| Reason::CardWrite;
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let Stamp { year, month, day, hour, minute, .. } = word.date;
    let by = if word.by_program { "program" } else { "person" };
    let (before, wants) = word.wants.map_or(("", ""), |wants| ("\nFor: ", wants));
    let asked = Text::<320>::from_format(format_args!(
        "Filetype: Oxiflipper asked for an update\nVersion: 1\nFolder: {folder}\nFrom: {VERSION}\n\
         Date: {year:04}-{month:02}-{day:02} {hour:02}:{minute:02}\nBy: {by}{before}{wants}\n"
    ));
    // An update that nobody can say more about is still an update.
    if let Ok(mut saving) = card.files.save(path(ASKED).map_err(failed)?).await
        && saving.write(asked.as_str().as_bytes()).await.is_ok()
    {
        let _ = saving.finish().await;
    }
    let pointer = Text::<120>::from_format(format_args!("/ext/{}", place.as_str()));
    let mut saving = card.files.save(path(POINTER).map_err(failed)?).await.map_err(failed)?;
    saving.write(pointer.as_str().as_bytes()).await.map_err(failed)?;
    saving.finish().await.map_err(failed)?;
    let (mut file, mut there) = (card.open(POINTER).await.map_err(failed)?, [0; 120]);
    let count = card.read(&mut file, 0, &mut there).await.map_err(|_| Reason::CardRead)?;
    if there[..count] == *pointer.as_str().as_bytes() { Ok(()) } else { Err(Reason::CardWrite) }
}

/// Restarts the device with what `start` asks of it, once the picture that says so is on the display. It only comes back
/// when nothing began, and then nobody finds an update that waits.
pub async fn restart(card: &dyn Card, clock: &dyn Clock, start: impl Future) {
    clock.sleep(LAST_PICTURE).await;
    // It is gone before there is an answer, or a little after it.
    let _ = start.await;
    clock.sleep(RESTART).await;
    let _ = OnCard::new(card, None).delete(POINTER).await;
}
