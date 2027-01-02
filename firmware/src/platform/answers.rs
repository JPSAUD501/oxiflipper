// SPDX-License-Identifier: GPL-3.0-only

//! The code that answers what programs ask about the settings. It has the words of all of them, which nobody else needs who
//! opens no page, so it is a [`Piece`]. It comes when a program asks, and stays for as long as it goes on with that.

use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_area_settings::answer;
use oxiflipper_modules::Refusal;
use oxiflipper_services::log::Level;
use oxiflipper_storage::Error;
use oxiflipper_ui::{card_code, oxi::ProblemCode};

use crate::{
    areas::App,
    arena::Arena,
    card::Keeper,
    log,
    piece::{Piece, load, piece},
};

/// Tells whoever has the shell to ask the counter again.
pub type News = Signal<NoopRawMutex, ()>;

pub type Counter = oxiflipper_area_settings::Counter<App>;

/// After so long without a question it goes. A program that reads all settings asks for the next ones at once.
const SECONDS: u64 = 2;

struct AboutSettings;

piece!(AboutSettings, "answers.piece", owns "areas/settings/src/answers.rs");

// SAFETY: the counter has the address of a function in the piece, and `Open` takes it back when this ends or is dropped.
// An answer goes out as bytes before the function is over, and a setting is changed by the code in the flash.
unsafe impl Piece for AboutSettings {
    type Job<'j> = (&'j Counter, &'j News);
    type Done = ();

    async fn perform((counter, news): Self::Job<'_>) {
        let open = counter.open(answer);
        news.signal(());
        while open.was_used() {
            Timer::after_secs(SECONDS).await;
        }
    }
}

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(counter: &'static Counter, news: &'static News, arena: &'static Arena, keeper: &'static Keeper) {
    loop {
        counter.wanted().await;
        match load::<AboutSettings>(arena, keeper).await {
            Ok(code) => code.perform((counter, news)).await,
            Err(refusal) => {
                log::say!(Level::Warning, "settings", "the code of the answers did not come: {refusal}");
                counter.refuse(problem(refusal));
                news.signal(());
            }
        }
    }
}

/// What the program hears that asked.
const fn problem(refusal: Refusal<Error>) -> ProblemCode {
    match refusal {
        Refusal::NoRoom => ProblemCode::TooManyOpen,
        Refusal::Unread(Error::NotFound) => ProblemCode::PartMissing,
        Refusal::Unread(error) => card_code(error),
        _ => ProblemCode::PartMissing,
    }
}
