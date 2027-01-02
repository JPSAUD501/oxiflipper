// SPDX-License-Identifier: GPL-3.0-only

//! Lends the radio of cards to the app that is open, for as long as it does something with it.

use core::{convert::Infallible, future::pending};

use embassy_futures::select::{Either, select};
use oxiflipper_app_nfc::Desk;
use oxiflipper_kit::{By, Refusal};
use oxiflipper_sandbox::Can;

use crate::{bench::Bench, turns::Turns};

const OTHER: Refusal = Refusal::InUse(By::Other);

/// Goes on for as long as the app is open, with the radio for whoever is there and `can` do this.
pub async fn serve(desk: &Desk, can: Can, bench: &Turns<Bench>, mut work: impl AsyncFnMut(&mut Bench)) -> Infallible {
    loop {
        desk.wanted(can).await;
        // The app is on the display, so whoever has the radio is something that the person let go on beside it.
        let Some(mut turn) = bench.try_take() else {
            desk.lose(OTHER);
            continue;
        };
        // Whoever wants it goes first.
        let give_way = async {
            bench.wanted().await;
            desk.lose(OTHER);
            pending::<Infallible>().await
        };
        match select(work(&mut turn), give_way).await {
            Either::First(()) => {}
            Either::Second(never) => match never {},
        }
    }
}
