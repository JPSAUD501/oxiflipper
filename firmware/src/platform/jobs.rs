// SPDX-License-Identifier: GPL-3.0-only

//! Does what the areas want. The interface has the shell and says what is wanted, with [`Foreman::round`], and hears what
//! became of it. Which driver does what is in `areas.rs`.

use embassy_futures::join::join;
use oxiflipper_app::Why;
use oxiflipper_foreman::{Foreman as Of, Spot};
use oxiflipper_ui::{Ending, Order, Registry, Work as _};
use oxiflipper_whole::Kind;

use crate::{
    areas::{self, Areas, FACTS, SIDES},
    platform::ending,
    ports::{given::Given, store::Store},
    power,
};

pub type Foreman = Of<Areas, FACTS, SIDES>;

/// The jobs of the screen that the person sees, one after the other.
#[embassy_executor::task]
pub async fn front(foreman: &'static Foreman, store: &'static Store, mut given: Given) {
    let clock = given.clock;
    let does = async |running: &areas::Running<'_>, order: &Order<<Areas as Registry>::Work>| {
        // Nothing begins once the device ends, and the end waits for what goes on.
        let Some(_working) = ending::begin(Kind::Job) else { return Ending::Stopped };
        // The charger is heard on every antenna, and an erase of the flash stops this core for longer than a signal waits.
        let _quiet = order.work.needs().has_bench().then(|| (power::pause_charging(), store.hold_still()));
        areas::work(running, order, &mut given).await
    };
    let stop = async {
        ending::begun().await;
        if let Some(number) = foreman.front() {
            foreman.stop(number, Why::Person);
        }
    };
    join(foreman.work(Spot::Front, clock, does), stop).await.0
}
