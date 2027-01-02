// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_modules::Needed;
use oxiflipper_ports::{
    Battery, Card, Charge, Clock, Missed, Permit, PlainFiles, but,
    machine::{Machine, Told, Trouble},
};
use oxiflipper_rescue::POINTER;
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_updating::{Reader, Rest, Speed};

use crate::{Own, path};

/// With less than this many percent and no cable the power could end in the middle.
const ENOUGH: u8 = 30;
/// Long enough for the last picture to get to the display, which keeps it over the restart.
const LAST_PICTURE: u64 = 500;
/// A device that is still here after this did not start again. It is longer than all that can hold a restart up: a card
/// that is being formatted has a minute, the rest of the end about ten seconds, and a key that is down ten more.
const RESTART: u64 = 90_000;

/// The parts of the device that this needs.
#[derive(Clone, Copy)]
pub struct Ports<'p> {
    pub card: &'p dyn Card,
    pub clock: &'p dyn Clock,
    pub battery: &'p dyn Battery,
    pub machine: &'p dyn Machine,
    /// What this firmware loads from the card.
    pub needed: Needed,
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

/// Restarts the device with what `start` asks of it, once the picture that says so is on the display. It only comes back
/// when it is still here, and then the word for the updater goes too: see [`forget`].
pub async fn restart(clock: &dyn Clock, start: impl Future<Output = Result<Told, Trouble>>) -> Result<(), Trouble> {
    clock.sleep(LAST_PICTURE).await;
    start.await?;
    clock.sleep(RESTART).await;
    Ok(())
}

/// Nobody finds an update that waits after this.
pub fn forget(files: PlainFiles<'_>) -> Result<(), Missed> {
    files.delete(path(POINTER)?).or_else(but(Error::NotFound))
}
