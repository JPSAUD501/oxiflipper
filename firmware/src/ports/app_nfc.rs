// SPDX-License-Identifier: GPL-3.0-only

//! Lends the radio of cards to the app that is open, for as long as it does something with it.

use core::{convert::Infallible, future::pending};

use embassy_futures::select::{Either, select};
use oxiflipper_app_nfc::{Desk, Worker};
use oxiflipper_kit::{By, Refusal};
use oxiflipper_ports::Random;

use super::near::{Antenna, Parts};
use crate::{bench::Bench, signals::Rings, turns::Turns};

const OTHER: Refusal = Refusal::InUse(By::Other);

/// Goes on for as long as the app is open, and then until the desk [rests](Desk::rests).
pub async fn serve(
    desk: &Desk,
    mut worker: Worker<'_>,
    bench: &Turns<Bench>,
    mut rings: Rings<'_>,
    random: &dyn Random,
) -> Infallible {
    loop {
        worker.rest().await;
        // The app is on the display, so whoever has the radio is something that the person let go on beside it.
        let Some(mut turn) = bench.try_take() else {
            desk.lose(OTHER);
            continue;
        };
        let mut antenna = Antenna::new(Parts::new(&mut turn, rings.reborrow(), random));
        // Whoever wants it goes first. What a reader changed still gets to its file.
        let give_way = async {
            bench.wanted().await;
            desk.lose(OTHER);
            pending::<Infallible>().await
        };
        match select(worker.work(&mut antenna), give_way).await {
            Either::First(()) => {}
            Either::Second(never) => match never {},
        }
    }
}
