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
//! The task only waits. What reads and writes is a [`Piece`], because it is seldom needed and never without a card.
//!
//! Whoever draws calls [`Wardrobe::dress`] before each use of the shell, and as soon as [`Wardrobe::news`] says so. Until it
//! did, nothing is written. After each use of the shell it calls [`Wardrobe::choose`] with the name in the settings.

use core::future::Future;

use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embassy_time::Timer;
use oxiflipper_card::Seen;
use oxiflipper_design::Color;
use oxiflipper_kept::NotWritten;
use oxiflipper_modules::Refusal;
use oxiflipper_ports::Files;
use oxiflipper_services::log::Level;
use oxiflipper_storage::Error;
use oxiflipper_theme::{NoCode, ThemeName, Unused, Wanted, Workshop, has_old, move_old};

use crate::{
    arena::Arena,
    card::Keeper,
    flash::{Flash, ThemePages, ThemeWriter},
    light, log,
    piece::{Piece, load, piece},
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
    pub keeper: &'static Keeper,
}

/// Has the cards and the flash, and does one errand with them.
struct Theme;

struct Job<'j> {
    tools: &'j Tools,
    errand: Errand<'j>,
}

#[derive(Clone, Copy)]
enum Errand<'j> {
    MoveOld,
    Take(&'j Wardrobe, &'j ThemeName),
}

piece!(Theme, "theme.piece", owns "crates/theme/src/letters.rs" "crates/theme/src/old.rs" "crates/theme/src/read.rs");

// SAFETY: what stays is in the wardrobe: a name, numbers and wakers, which are of the executor. The locks of the tools are
// free again when the errand ends, and until then whoever waits for one left a waker of its own there.
unsafe impl Piece for Theme {
    type Job<'j> = Job<'j>;
    type Done = Result<(), Unused>;

    async fn perform(job: Self::Job<'_>) -> Result<(), Unused> {
        let Job { tools, errand } = job;
        let mut desk = tools.desk.lock().await;
        let files = &mut Files::new(desk.card());
        match errand {
            Errand::MoveOld => move_old(files).await.map_err(Unused::Card),
            Errand::Take(wardrobe, theme) => wardrobe.take(files, theme, async || tools.writer().await).await,
        }
    }
}

impl Tools {
    async fn writer(&self) -> Result<ThemeWriter<'static>, NotWritten> {
        self.flash.take(self.core).await.map(ThemeWriter).map_err(|_| NotWritten)
    }

    async fn does(&self, errand: Errand<'_>) -> Result<(), Unused> {
        let code = load::<Theme>(self.arena, self.keeper).await.map_err(|refusal| match refusal {
            Refusal::NoRoom => Unused::NoCode(NoCode::NoRoom),
            Refusal::OtherBuild(_) => Unused::NoCode(NoCode::OtherBuild),
            Refusal::Unread(error @ Error::Gone) => Unused::Card(error),
            Refusal::Unknown | Refusal::Cut | Refusal::Changed | Refusal::Unread(_) => Unused::NoCode(NoCode::Damaged),
        })?;
        code.perform(Job { tools: self, errand }).await
    }
}

impl Workshop for Tools {
    type Shelf = ThemePages;

    async fn still(&self, is_awaited: bool) {
        self.store.still(is_awaited).await;
    }

    async fn unless_timed<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        self.store.unless_timed(work).await
    }

    /// A person who waits hears at once that there is no room. Otherwise it comes as soon as there is some.
    async fn take(&self, wardrobe: &Wardrobe, wanted: Wanted<'_>) -> Result<(), Unused> {
        loop {
            match self.does(Errand::Take(wardrobe, wanted.theme)).await {
                Err(Unused::NoCode(NoCode::NoRoom)) if !wanted.is_awaited => Timer::after_secs(1).await,
                done => return done,
            }
        }
    }
}

#[embassy_executor::task]
pub async fn run(wardrobe: &'static Wardrobe, tools: Tools) {
    let mut cards = defmt::unwrap!(tools.keeper.listen());
    loop {
        if let Either::First(seen) = select(cards.next(), wardrobe.choice()).await {
            // Without a card it is taken when one comes.
            if !matches!(seen, Seen::Ready { .. }) {
                continue;
            }
            let has_old = has_old(&mut Files::new(tools.desk.lock().await.card())).await;
            if has_old && let Err(why) = tools.does(Errand::MoveOld).await {
                log::say!(Level::Warning, "theme", "the old themes stay where they are: {why:?}");
            }
        }
        light::starts(Color::Purple);
        if let Err(why) = wardrobe.fetch(&tools).await {
            log::say!(Level::Warning, "theme", "the chosen theme is not taken from this card: {why:?}");
        }
    }
}
