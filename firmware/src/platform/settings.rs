// SPDX-License-Identifier: GPL-3.0-only

//! The settings that a card brings: those of Momentum, once, and the files that both firmwares change. What counts when is
//! decided in `crates/choices`, and here is when the card is read: each time that one is there, after something was chosen
//! that belongs into a file, and when somebody changed the files, who calls [`Choices::read_again`].

use embassy_executor::Spawner;
use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use oxiflipper_card::Seen;
use oxiflipper_choices::{Choices, Said, Why};
use oxiflipper_ports::Files;
use oxiflipper_services::log::Level;
use oxiflipper_storage::Error;

use super::{region::Country, trash};
use crate::{arena::Arena, card::Keeper, log, placed::once_there_is_room, ports::files::OwnDesk};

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
    tasks.spawn(defmt::unwrap!(run(choices, keeper, desk, country, arena)));
}

#[embassy_executor::task]
async fn run(
    choices: &'static Choices,
    keeper: &'static Keeper,
    mut desk: OwnDesk,
    country: &'static Country,
    arena: &'static Arena,
) {
    let mut listener = defmt::unwrap!(keeper.listen());
    let mut news = listener.next().await;
    loop {
        news = if let Seen::Ready { serial } = news {
            // A card that goes ends what was read of it, and the next one is read from the start.
            match select(listener.next(), read(serial, choices, &mut desk, country, arena)).await {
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

/// For as long as this card is there.
async fn read(serial: u32, choices: &Choices, desk: &mut OwnDesk, country: &Country, arena: &Arena) -> ! {
    once_there_is_room(arena, async || trash::look(serial, &mut Files::new(desk.card())).await).await;
    let mut why = Why::Card;
    loop {
        let say = |said: Said<'_>| say(said, country);
        match once_there_is_room(arena, async || choices.read(&mut Files::new(desk.card()), why, &say).await).await {
            // Somebody saves something long, and nobody asks a second time for this.
            Err(Error::InUse) => {
                Timer::after_secs(1).await;
                continue;
            }
            Err(error) => log::say!(Level::Error, "settings", "the card was not read to its end: {error:?}"),
            Ok(()) => {}
        }
        why = choices.asked().await;
    }
}

fn say(said: Said<'_>, country: &Country) {
    match said {
        Said::Region(file) => country.take(file),
        Said::Line { path, name, fault } => {
            log::say!(Level::Warning, "settings", "{path}: {name} cannot be used: {fault:?}");
        }
        Said::Unusable { path, why: Some(why), aside: None } => {
            log::say!(Level::Warning, "settings", "{path} is left as it is: {why:?}");
        }
        Said::Unusable { path, aside, .. } => {
            log::say!(Level::Error, "settings", "{path} is no such file, and now {}", aside.unwrap_or_default());
        }
        Said::Failed { path, error } => log::say!(Level::Error, "settings", "{path}: {error:?}"),
    }
}
