// SPDX-License-Identifier: GPL-3.0-only

//! Owns the theme: the pages of the flash that it lies in, and which one the screens are drawn with.
//!
//! - **At the start,** [`wardrobe`] looks what is in the flash. It counts when it is the one that the person chose, before a
//!   card is read and also without one.
//! - **When a card comes,** the themes of the first versions of Momentum go to where they are now, and the chosen theme is
//!   taken from it when it is not in the flash yet.
//! - **When the person uses another one,** the job of the area prepares it and waits in [`Fitting::try_on`](oxiflipper_theme::Fitting::try_on) until this
//!   has brought it to the screens.
//!
//! Whoever draws calls [`Wardrobe::dress`] before each use of the shell, and as soon as [`Wardrobe::news`] says so. Until it
//! did, nothing is written. After each use of the shell it calls [`Wardrobe::choose`] with the name in the settings.

use core::future::Future;

use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use oxiflipper_card::Seen;
use oxiflipper_design::Color;
use oxiflipper_kept::NotWritten;
use oxiflipper_ports::Files;
use oxiflipper_services::log::Level;
use oxiflipper_theme::{ThemeName, Workshop, move_old};

use crate::{
    arena::Arena,
    card::Keeper,
    flash::{Flash, ThemePages, ThemeWriter},
    light, log,
    placed::once_there_is_room,
    ports::{files::OwnDesk, store::Store},
    second_core::SecondCore,
};

pub type Wardrobe = oxiflipper_theme::Wardrobe<ThemePages>;

/// The name is that of the settings, and empty for the original.
pub fn wardrobe(chosen: ThemeName) -> Wardrobe {
    Wardrobe::new(ThemePages, chosen)
}

/// What a theme needs until it is in the flash. The desk is only taken while a card is read, because others have their files
/// through it too.
pub struct Tools {
    pub flash: &'static Flash,
    pub core: &'static SecondCore,
    pub store: &'static Store,
    pub desk: &'static Mutex<NoopRawMutex, OwnDesk>,
    pub arena: &'static Arena,
}

impl Workshop for Tools {
    type Writer = ThemeWriter<'static>;

    async fn still(&self, is_awaited: bool) {
        self.store.still(is_awaited).await;
    }

    async fn unless_timed<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        self.store.unless_timed(work).await
    }

    async fn with_card<T>(&self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T {
        work(&mut Files::new(self.desk.lock().await.card())).await
    }

    async fn writer(&self) -> Result<ThemeWriter<'static>, NotWritten> {
        self.flash.take(self.core).await.map(ThemeWriter).map_err(|_| NotWritten)
    }
}

#[embassy_executor::task]
pub async fn run(wardrobe: &'static Wardrobe, keeper: &'static Keeper, tools: Tools) {
    let mut cards = defmt::unwrap!(keeper.listen());
    loop {
        if let Either::First(seen) = select(cards.next(), wardrobe.choice()).await {
            // Without a card it is taken when one comes.
            if !matches!(seen, Seen::Ready { .. }) {
                continue;
            }
            if let Err(error) = once_there_is_room(tools.arena, || tools.with_card(move_old)).await {
                log::say!(Level::Warning, "theme", "the old themes stay where they are: {error:?}");
            }
        }
        light::starts(Color::Purple);
        if let Err(why) = once_there_is_room(tools.arena, || wardrobe.fetch(&tools)).await {
            log::say!(Level::Warning, "theme", "the chosen theme is not taken from this card: {why:?}");
        }
    }
}
