// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "mods"))]

use core::{cell::Cell, pin::pin};

use oxiflipper_app::Outbox;
use oxiflipper_area_mods::Found;
pub use oxiflipper_area_mods::Mods;
use oxiflipper_ports::{
    Permit,
    mods::{Key, Mods as Shelves, Shelf},
};
use oxiflipper_ui::{Ending, Told};

use super::pass_on;
use crate::Job;

pub struct ModsPorts<'p> {
    pub shelf: &'p dyn Shelf,
    /// The mod to open once this work is over. It needs the memory that this part has, so the firmware opens it.
    pub opens: &'p Cell<Option<Key>>,
}

/// A list gives all rows that its screen has room for, and how many there are.
const AT_ONCE: usize = 15;

pub(crate) async fn work(job: Job<'_, Mods>) -> Ending {
    let mut shelves = Shelves::new(job.ports.shelf);
    let permit = job.permit.map(|permit| permit as &dyn Permit);
    let outbox = Outbox::<Found, AT_ONCE>::new();
    let mut tell = |told: Told<Found>| pass_on(told, &outbox, &job.tell);
    let work = pin!(async {
        match job.work.begin(&mut shelves, permit, &mut tell).await {
            Ok(key) => {
                job.ports.opens.set(key);
                Ending::Done
            }
            Err(ending) => ending,
        }
    });
    job.stop.race(|| outbox.empty_into(&job.tell, work)).await.unwrap_or(Ending::Stopped)
}
