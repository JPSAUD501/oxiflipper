// SPDX-License-Identifier: GPL-3.0-only

//! Lends the radio of cards to the app that is open, for as long as it does something with it.

use core::convert::Infallible;

use oxiflipper_app_nfc::{Desk, Worker};
use oxiflipper_kit::{By, Refusal};
use oxiflipper_ports::Random;
use oxiflipper_sandbox::Files;

use super::near::{Antenna, Parts};
use crate::{bench::Bench, turns::Turns};

/// Goes on for as long as the app is open, and then until the desk [rests](Desk::rests).
pub async fn serve(
    desk: &Desk,
    mut worker: Worker<'_, impl Files>,
    bench: &Turns<Bench>,
    random: &dyn Random,
) -> Infallible {
    loop {
        worker.rest().await;
        // The app is on the display, so whoever has the radio is something that the person let go on beside it.
        let Some(mut turn) = bench.try_take() else {
            desk.lose(Refusal::InUse(By::Other));
            continue;
        };
        worker.work(&mut Antenna::new(Parts::new(&mut turn, random))).await;
    }
}
