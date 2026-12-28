// SPDX-License-Identifier: GPL-3.0-only

//! As `src/platform/jobs.rs`, with a task for each place beside the front.

use embassy_executor::Spawner;
use embassy_futures::join::join;
use oxiflipper_app::Why;
use oxiflipper_catalog::Work;
use oxiflipper_foreman::{Foreman as Of, Side, Spot};
use oxiflipper_ui::{Ending, Order, Work as _};
use oxiflipper_whole::Kind;

use crate::{
    areas::{self, Areas, FACTS, Held, SIDES},
    people,
    platform::ending,
    ports::{clock::Ticking, given::Given, store::Store},
    power,
    works::{self, Lent},
};

pub type Foreman = Of<Areas, FACTS, SIDES, Held>;

#[embassy_executor::task]
pub async fn front(foreman: &'static Foreman, store: &'static Store, given: Given) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let lent = Lent::new(given, store);
    people::start(tasks, &lent);
    for side in Side::ALL {
        tasks.spawn(defmt::unwrap!(beside(foreman, side, store, lent.again())));
    }
    let stop = async {
        ending::begun().await;
        if let Some(number) = foreman.front() {
            foreman.stop(number, Why::Person);
        }
    };
    join(work(foreman, Spot::Front, store, lent), stop).await.0
}

/// Those that go on beside the screen: the 5 V, what listens, the beacon, and what a program asked for.
#[embassy_executor::task(pool_size = SIDES)]
async fn beside(foreman: &'static Foreman, side: Side, store: &'static Store, lent: Lent) {
    work(foreman, Spot::Beside(side), store, lent).await
}

async fn work(foreman: &'static Foreman, spot: Spot, store: &'static Store, mut lent: Lent) -> ! {
    let does = async |running: &areas::Running<'_>, order: &Order<Work>, held: Option<&mut Held>| {
        let Some(_working) = ending::begin(Kind::Job) else { return Ending::Stopped };
        let _quiet = order.work.needs().has_bench().then(|| (power::pause_charging(), store.hold_still()));
        works::work(running, order, held, &mut lent).await
    };
    foreman.work_with(spot, &Ticking, does).await
}
