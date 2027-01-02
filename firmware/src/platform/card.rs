// SPDX-License-Identifier: GPL-3.0-only

//! Answers all who want files. The card itself is looked after in `card.rs`, and whoever shows it or tells a program
//! about it listens to its [`Keeper`].

use embassy_executor::Spawner;
use embassy_futures::join::join;
use oxiflipper_card::State;
use oxiflipper_ports::{Clock, Sheet, refuse_late, serve};

use crate::{
    arena::lasting,
    card::Keeper,
    ports::files::{All, Desks, desks},
};

/// Gives the desks to whoever makes the jobs, and answers them from here on. The clock can be of the task alone.
pub fn start(tasks: Spawner, keeper: &'static Keeper, clock: &'static dyn Clock) -> Desks {
    let (desks, all) = desks();
    let sheet = lasting!(Sheet, Sheet::new());
    tasks.spawn(defmt::unwrap!(answer(keeper, all, sheet, clock)));
    desks
}

#[embassy_executor::task(name = "files", embassy_executor = oxiflipper_firmware_lasting)]
async fn answer(keeper: &'static Keeper, desks: All, sheet: &'static Sheet, clock: &'static dyn Clock) {
    // What the device keeps waits for its turn, however long that takes: nobody looks at it meanwhile, and a file that was
    // written by halves would need more than another try.
    let [in_a_hurry @ .., _device] = &desks;
    join(
        serve(async || keeper.files().await, &desks, sheet, clock),
        refuse_late(in_a_hurry, clock, &|| keeper.state() == State::Starting),
    )
    .await;
}
