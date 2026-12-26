// SPDX-License-Identifier: GPL-3.0-only

//! The settings that a card brings: those of Momentum, once, and the files that both firmwares change. What counts when is
//! decided in `crates/choices`, and here is when the card is read: each time that one is there, after something was chosen
//! that belongs into a file, and when somebody changed the files, who calls [`Choices::read_again`].

use embassy_executor::Spawner;
use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use oxiflipper_card::Seen;
use oxiflipper_choices::{Choices, Said, Why};
use oxiflipper_ports::{Files, Store};
use oxiflipper_services::log::Level;
use oxiflipper_storage::Error;

use crate::{card::Keeper, log, ports::files::OwnDesk};

/// Gets the file that says in which country the device is, or that there is none, each time that a card is read.
pub type OnRegion = &'static dyn Fn(Option<&[u8]>);

/// Reads each card from here on. Whoever has the shell gave it what the store has before that, with
/// [`Choices::bring_back`], and then calls [`Choices::turn`] each time that the shell did something, and when
/// [`Choices::waits`] says so.
pub fn start(
    tasks: Spawner,
    keeper: &'static Keeper,
    desk: OwnDesk,
    store: &'static dyn Store,
    on_region: OnRegion,
) -> &'static Choices {
    let choices: &Choices = defmt::unwrap!(cortex_m::singleton!(: Choices = Choices::new(store)));
    tasks.spawn(defmt::unwrap!(run(choices, keeper, desk, on_region)));
    choices
}

#[embassy_executor::task]
async fn run(choices: &'static Choices, keeper: &'static Keeper, mut desk: OwnDesk, on_region: OnRegion) {
    let mut listener = defmt::unwrap!(keeper.listen());
    let mut news = listener.next().await;
    loop {
        news = if matches!(news, Seen::Ready { .. }) {
            // A card that goes ends what was read of it, and the next one is read from the start.
            match select(listener.next(), read(choices, &mut desk, on_region)).await {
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
async fn read(choices: &Choices, desk: &mut OwnDesk, on_region: OnRegion) -> ! {
    let mut why = Why::Card;
    loop {
        match choices.read(&mut Files::new(desk.card()), why, &|said| say(said, on_region)).await {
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

fn say(said: Said<'_>, on_region: OnRegion) {
    match said {
        Said::Region(file) => on_region(file),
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
