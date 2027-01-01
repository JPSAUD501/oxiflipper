// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "find"))]

pub use oxiflipper_area_find::Find;
use oxiflipper_area_find::{Found, Keeper, Parts, Watching, Work};
use oxiflipper_ports::{Card, Clock, finding::Finding};
use oxiflipper_ui::Ending;

use crate::Job;

/// How soon the screen shows what the device did with the beacon, in milliseconds.
const LOOKS: u64 = 250;

pub struct FindPorts<'p> {
    pub card: &'p dyn Card,
    pub clock: &'p dyn Clock,
    /// The beacon goes on with no screen, so it is in the flash.
    pub finding: &'p dyn Finding,
    /// The name of the program that has the link.
    pub who: &'p str,
}

pub(crate) async fn work(job: Job<'_, Find>) -> Ending {
    let FindPorts { card, clock, finding, who } = job.ports;
    let work = async {
        let mut keeper = Keeper::new(Parts { card, clock, finding });
        if *job.work != Work::Watch {
            // What was asked for, the options of the card, and how it is now.
            let mut found = [None, None, None];
            let mut places = found.iter_mut();
            let mut tell = |one| {
                if let Some(place) = places.next() {
                    *place = Some(one);
                }
            };
            let ending = keeper.work(job.work, job.permit, who, &mut tell).await;
            for one in found.into_iter().flatten() {
                job.tell.fact(one).await;
            }
            return ending.unwrap_or(Ending::Done);
        }
        let mut watching = Watching::default();
        loop {
            if let Some(how) = keeper.tend().await {
                job.tell.fact(Found::How(how)).await;
            }
            if let Some(standing) = watching.look(&keeper) {
                job.tell.fact(Found::Standing(standing)).await;
            }
            clock.sleep(LOOKS).await;
        }
    };
    job.stop.race(|| work).await.unwrap_or(Ending::Stopped)
}
