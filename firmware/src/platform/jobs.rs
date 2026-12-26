// SPDX-License-Identifier: GPL-3.0-only

//! Does what the areas want. The interface has the shell and says what is wanted, with [`Foreman::round`], and hears what
//! became of it. Which driver does what is in `areas.rs`.

use oxiflipper_foreman::{Foreman as Of, Spot};
use oxiflipper_ui::{App as Runs, Order};

use crate::{
    areas::{self, App, FACTS, SIDES},
    ports::{given::Given, store::Store},
    power,
};

pub type Foreman = Of<App, FACTS, SIDES>;

/// The jobs of the screen that the person sees, one after the other.
#[embassy_executor::task]
pub async fn front(foreman: &'static Foreman, store: &'static Store, mut given: Given) {
    let clock = given.clock;
    let does = async |running: &areas::Running<'_>, order: &Order<<App as Runs>::Work>| {
        // The charger is heard on every antenna, and an erase of the flash stops this core for longer than a signal waits.
        let _quiet = areas::needs(&order.work).has_bench().then(|| (power::pause_charging(), store.hold_still()));
        areas::work(running, order, &mut given).await
    };
    foreman.work(Spot::Front, clock, does).await
}
