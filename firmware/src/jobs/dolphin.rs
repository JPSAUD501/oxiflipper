// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_animations::{Bench, Piece, Play, Tools, play};
use oxiflipper_app::Tell;
use oxiflipper_ports::{Files, Random, Stop};
use oxiflipper_ui::{Ending, card_code};

use crate::ports::clock::Ticking;

/// Plays the animations of the first screen, until nobody wants them or the card is gone. It takes nothing but the card, so
/// it needs [`NOTHING`](oxiflipper_app::Needs::NOTHING) of the runner.
///
/// `takes` gives what it is to go on with, from [`Running::changes`](oxiflipper_app::Running::changes). So whoever has the
/// shell asks for [`Shell::change`](oxiflipper_ui::Shell::change) as often as for the next order, or no key wakes the dolphin.
pub async fn work<F: From<Piece>>(
    first: &Play,
    takes: &dyn Fn() -> Option<Play>,
    files: &mut Files<'_>,
    random: &dyn Random,
    stop: &Stop,
    tell: &Tell<'_, F>,
) -> Ending {
    let mut bench = Bench::new();
    let tools = Tools { files, clock: &Ticking, random, bench: &mut bench };
    match stop.race(|| play(tools, first, takes, tell)).await {
        Ok(Ok(())) => Ending::Done,
        Ok(Err(error)) => Ending::Failed(card_code(error)),
        Err(_) => Ending::Stopped,
    }
}
