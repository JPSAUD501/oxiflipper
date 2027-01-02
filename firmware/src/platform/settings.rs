// SPDX-License-Identifier: GPL-3.0-only

//! The settings that a card brings: those of Momentum, once, and the files that both firmwares change. What counts when is
//! decided in `crates/choices`, and here is when the card is read: each time that one is there, after something was chosen
//! that belongs into a file, and when somebody changed the files, who calls [`Choices::read_again`].
//!
//! The task only waits. What reads and writes the files is a [`Piece`], because without a card there is nothing to read.

use embassy_executor::Spawner;
use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use oxiflipper_card::Seen;
use oxiflipper_choices::{Choices, Said, Why};
use oxiflipper_modules::Refusal;
use oxiflipper_ports::Files;
use oxiflipper_services::log::Level;
use oxiflipper_storage::Error;

use super::{region::Country, trash};
use crate::{
    arena::Arena,
    card::Keeper,
    log,
    piece::{Piece, load, piece},
    ports::files::OwnDesk,
};

/// Reads the settings that a card has, and writes those that both firmwares have on it.
struct FromCard;

struct Job<'j> {
    choices: &'j Choices,
    desk: &'j mut OwnDesk,
    why: Why,
    country: &'j Country,
}

piece!(
    FromCard, "settings.piece",
    owns "crates/choices/src/card.rs" "crates/choices/src/old.rs" "crates/choices/src/shared.rs"
    "crates/old-settings/src/checked.rs" "crates/old-settings/src/device.rs" "crates/old-settings/src/options.rs"
    "crates/old-settings/src/reading.rs" "crates/old-settings/src/text.rs"
);

// SAFETY: what stays is in the choices, as numbers, values and wakers of the executor, and in the country, whose region is
// numbers. The log has its lines as bytes.
unsafe impl Piece for FromCard {
    type Job<'j> = Job<'j>;
    type Done = Result<(), Error>;

    async fn perform(Job { choices, desk, why, country }: Self::Job<'_>) -> Result<(), Error> {
        choices.read(&mut Files::new(desk.card()), why, &|said| say(said, country)).await
    }
}

/// What it has for as long as the device is on.
struct Tools {
    choices: &'static Choices,
    country: &'static Country,
    arena: &'static Arena,
    keeper: &'static Keeper,
    desk: OwnDesk,
}

/// Reads each card from here on, and tells the country what file it has. Whoever has the shell gave it what the store has
/// before that, with [`Choices::bring_back`], and then calls [`Choices::turn`] each time that the shell did something, and
/// when [`Choices::waits`] says so.
pub fn start(
    tasks: Spawner,
    keeper: &'static Keeper,
    desk: OwnDesk,
    choices: &'static Choices,
    country: &'static Country,
    arena: &'static Arena,
) {
    tasks.spawn(defmt::unwrap!(run(Tools { choices, country, arena, keeper, desk })));
}

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
async fn run(mut tools: Tools) {
    let choices = tools.choices;
    let mut listener = tools.keeper.listen();
    let mut news = listener.next().await;
    loop {
        news = if let Seen::Ready { serial } = news {
            // A card that goes ends what was read of it, and the next one is read from the start.
            match select(listener.next(), tools.read(serial)).await {
                Either::First(news) => {
                    choices.card_is_gone();
                    news
                }
                Either::Second(never) => never,
            }
        } else {
            listener.next().await
        };
    }
}

impl Tools {
    /// For as long as this card is there.
    async fn read(&mut self, serial: u32) -> ! {
        trash::look(serial, &mut Files::new(self.desk.card())).await;
        let mut why = Why::Card;
        loop {
            match load::<FromCard>(self.arena, self.keeper).await {
                // Nobody waits for it, so it comes as soon as there is room.
                Err(Refusal::NoRoom | Refusal::Unread(Error::InUse)) => {
                    Timer::after_secs(1).await;
                    continue;
                }
                Err(refusal) => {
                    log::say!(Level::Warning, "settings", "the settings of this card stay there: {refusal}");
                }
                Ok(code) => {
                    let Self { choices, country, desk, .. } = self;
                    match code.perform(Job { choices, desk, why, country }).await {
                        // Somebody saves something long, and nobody asks a second time for this.
                        Err(Error::InUse) => {
                            Timer::after_secs(1).await;
                            continue;
                        }
                        Err(error) => {
                            log::say!(Level::Error, "settings", "the card was not read to its end: {error:?}");
                        }
                        Ok(()) => {}
                    }
                }
            }
            why = self.choices.asked().await;
        }
    }
}

fn say(said: Said<'_>, country: &Country) {
    match said {
        Said::Region(file) => country.take(file),
        Said::Line { path, name, fault } => {
            log::say!(Level::Warning, "settings", "{path}: {name} cannot be used: {fault:?}");
        }
        Said::Unusable { path, why: Some(why), aside: None } => {
            log::say!(Level::Warning, "settings", "{path} is left as it is: {why}");
        }
        Said::Unusable { path, aside, .. } => {
            log::say!(Level::Error, "settings", "{path} is no such file, and now {}", aside.unwrap_or_default());
        }
        Said::Failed { path, error } => log::say!(Level::Error, "settings", "{path}: {error:?}"),
    }
}
