// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "find"))]

use core::future::poll_fn;
use core::task::{Context, Poll};

pub use oxiflipper_area_find::Find;
use oxiflipper_area_find::{Found, Work};
use oxiflipper_ui::{Ending, Permit, Told};

use crate::Job;

/// Whoever has the [`Keeper`](oxiflipper_area_find::Keeper). The beacon goes on with no screen and after a restart, so that
/// one is in the flash, and does the works of the screens too. The part only asks how far they are.
pub trait Keeps {
    /// What comes next of this work. After [`Told::Over`] nobody asks again, and when this is dropped before that, the work
    /// is over there too.
    fn poll_next(&mut self, cx: &mut Context<'_>, work: &Work, permit: Option<&Permit>) -> Poll<Told<Found>>;
}

pub struct FindPorts<'p> {
    pub keeper: &'p mut dyn Keeps,
}

pub(crate) async fn work(job: Job<'_, Find>) -> Ending {
    let work = async {
        loop {
            match poll_fn(|cx| job.ports.keeper.poll_next(cx, job.work, job.permit)).await {
                Told::Found(found) => job.tell.fact(found).await,
                Told::Progress { done, total } => job.tell.progress(done, total),
                Told::Over(ending) => return ending,
            }
        }
    };
    job.stop.race(|| work).await.unwrap_or(Ending::Stopped)
}
