// SPDX-License-Identifier: GPL-3.0-only

//! Plays the animations of the first screen, until nobody wants them or the card is gone. What plays them comes from the
//! card, where the animations are too, and is in the arena only while the dolphin is on the display. It takes nothing else,
//! so it needs [`NOTHING`](oxiflipper_app::Needs::NOTHING) of the runner.

use embassy_time::Timer;
use oxiflipper_animations::{Bench, Play, Tools, play};
use oxiflipper_app::{Hears, Tell};
use oxiflipper_area_home::Found;
use oxiflipper_modules::Refusal;
use oxiflipper_ports::{Card, Files, Random, Stop};
use oxiflipper_ui::{Ending, card_code, oxi::ProblemCode};

use crate::{
    arena::Arena,
    card::Keeper,
    piece::{Piece, load, piece},
    ports::clock::Ticking,
};

/// In milliseconds.
const AGAIN: u64 = 500;

struct Player;

pub struct Job<'j> {
    pub first: &'j Play,
    /// Gives what it is to go on with, from [`Running::changes`](oxiflipper_app::Running::changes). So whoever has the shell
    /// asks for [`Shell::change`](oxiflipper_ui::Shell::change) as often as for the next order, or no key wakes the dolphin.
    pub takes: &'j dyn Fn() -> Option<Play>,
    pub card: &'j dyn Card,
    pub random: &'j dyn Random,
    pub stop: &'j Stop,
    pub hears: &'j dyn Hears<Found>,
}

piece!(Player, "dolphin.piece", owns "crates/animations/src/play.rs");

// SAFETY: what the screen hears is its own to keep: names, numbers, dots and letters. Nothing else stays but wakers, which are
// of the executor.
unsafe impl Piece for Player {
    type Job<'j> = Job<'j>;
    type Done = Ending;

    async fn perform(job: Self::Job<'_>) -> Ending {
        let Job { first, takes, card, random, stop, hears } = job;
        let (mut files, mut bench) = (Files::new(card), Bench::new());
        let tools = Tools { files: &mut files, clock: &Ticking, random, bench: &mut bench };
        let tell = Tell::new(hears);
        match stop.race(|| play(tools, first, takes, &tell)).await {
            Ok(Ok(())) => Ending::Done,
            Ok(Err(error)) => Ending::Failed(card_code(error)),
            Err(_) => Ending::Stopped,
        }
    }
}

/// Until its code is there the dolphin of the firmware is. It comes as soon as there is room for it. When it cannot be read,
/// the next key tries again.
pub async fn work(job: Job<'_>, arena: &'static Arena, keeper: &'static Keeper) -> Ending {
    let loaded = job.stop.race(async || {
        loop {
            match load::<Player>(arena, keeper).await {
                Err(Refusal::NoRoom) => Timer::after_millis(AGAIN).await,
                loaded => return loaded,
            }
        }
    });
    match loaded.await {
        Ok(Ok(code)) => code.perform(job).await,
        Ok(Err(Refusal::Unread(error))) => Ending::Failed(card_code(error)),
        Ok(Err(_)) => Ending::Failed(ProblemCode::Unsupported),
        Err(_) => Ending::Stopped,
    }
}
