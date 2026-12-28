// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_modules::Listed;
use oxiflipper_ports::{
    Battery, Card, Charge, Clock, Permit,
    machine::{Machine, Told, Trouble},
};
use oxiflipper_rescue::POINTER;
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_update::{Files as _, UNTOLD};
use oxiflipper_updating::{ASKED, Reader, Rest, Speed};

use crate::{OnCard, Own, Place, VERSION, known_speed, path};

/// With less than this many percent and no cable the power could end in the middle.
const ENOUGH: u8 = 30;
/// Long enough for the last picture to get to the display, which keeps it over the restart.
pub(crate) const LAST_PICTURE: u64 = 500;
/// A device that is still here after this did not start again. It is longer than all that can hold a restart up: a card
/// that is being formatted has a minute, the rest of the end about ten seconds, and a key that is down ten more.
pub(crate) const RESTART: u64 = 90_000;

/// The parts of the device that this needs.
#[derive(Clone, Copy)]
pub struct Ports<'p> {
    pub card: &'p dyn Card,
    pub clock: &'p dyn Clock,
    pub battery: &'p dyn Battery,
    pub machine: &'p dyn Machine,
    /// The parts of this firmware that are on the card.
    pub parts: &'p [Listed],
    pub own: Own<'p>,
}

/// Who asked, and what shows that they may.
#[derive(Clone, Copy)]
pub struct Asker<'p> {
    /// None for what only reads.
    pub permit: Option<&'p dyn Permit>,
    /// The name of the program that asked. There is none when the person did it.
    pub program: Option<&'p str>,
}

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
    /// How the person reads, for the updater.
    pub reader: Reader,
    /// Where the bar is, for the updater, which goes on from there.
    pub rest: Rest,
    /// How fast this card is, for the next update, when this one found out.
    pub speed: Option<Speed>,
}

/// Writes down which package it is, for the updater, and who asked for it, for the screens after it. What the person set
/// goes to the card too, for the copy that the updater makes before it changes anything.
pub async fn leave_word(card: &mut OnCard<'_, '_>, place: &Place, word: Word<'_>, own: Own<'_>) -> Result<(), Error> {
    own.write(card).await?;
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let Stamp { year, month, day, hour, minute, .. } = word.date;
    let by = if word.by_program { "program" } else { "person" };
    let (before, wants) = word.wants.map_or(("", ""), |wants| ("\nFor: ", wants));
    // Whoever asks for this one is past the end of the last one.
    let _ = card.delete(UNTOLD).await;
    // An update that nobody can say more about is still an update.
    let speed = match word.speed {
        None => known_speed(card).await.unwrap_or_default(),
        speed => speed,
    };
    let mut asked = Text::<384>::from_format(format_args!(
        "Filetype: Oxiflipper asked for an update\nVersion: 1\nFolder: {folder}\nFrom: {VERSION}\n\
         Date: {year:04}-{month:02}-{day:02} {hour:02}:{minute:02}\nBy: {by}{before}{wants}\n{}{}",
        word.reader.lines().as_str(),
        word.rest.lines().as_str()
    ));
    if let Some(Speed(speed)) = speed {
        let _ = asked.write_fmt(format_args!("Speed: {speed}\n"));
    }
    let _ = save(card, ASKED, asked.as_str()).await;
    let pointer = Text::<120>::from_format(format_args!("/ext/{}", place.as_str()));
    save(card, POINTER, pointer.as_str()).await?;
    let (mut file, mut there) = (card.open(POINTER).await?, [0; 120]);
    let count = card.read(&mut file, 0, &mut there).await?;
    if there[..count] == *pointer.as_str().as_bytes() { Ok(()) } else { Err(Error::Damaged) }
}

pub(crate) async fn save(card: &mut OnCard<'_, '_>, name: &str, text: &str) -> Result<(), Error> {
    let mut saving = card.files.save(path(name)?).await?;
    saving.write(text.as_bytes()).await?;
    saving.finish().await
}

/// Restarts the device with what `start` asks of it, once the picture that says so is on the display. It only comes back
/// when nothing began, and then nobody finds an update that waits.
pub async fn restart(card: &dyn Card, clock: &dyn Clock, start: impl Future<Output = Result<Told, Trouble>>) {
    clock.sleep(LAST_PICTURE).await;
    if start.await.is_ok() {
        clock.sleep(RESTART).await;
    }
    let _ = OnCard::new(card, None).delete(POINTER).await;
}
