// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, with the ports of the device.

use oxiflipper_app::Tell;
use oxiflipper_packages::{Asker, Ports};
use oxiflipper_ports::Stop;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;
use oxiflipper_update::{Reason, Workspace};

use crate::work::{Found, Work};

mod backup;
mod install;
mod look;
mod repair;

pub use backup::{keep, restore};
pub use install::{install, recover, wait_for_cable};
pub use look::look;
pub(crate) use repair::MOST_CHANGED;
pub use repair::repair;

/// Does a work to its end, or until it is told to stop. There is one [`Workspace`], and it is lent for as long as this
/// goes on. A device that lends it only to who needs it, or that has no room for all of this at once, calls the one that
/// this calls.
pub async fn work(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    match work {
        Work::Look | Work::Describe { .. } | Work::News { .. } | Work::Last | Work::Page { .. } => {
            look(work, ports, asker, stop, tell).await
        }
        Work::Backups | Work::Save { .. } => keep(work, ports, asker, stop, tell).await,
        Work::WaitForCable => wait_for_cable(ports, stop).await,
        Work::Check { .. } | Work::Install { .. } => install(work, ports, asker, space, stop, tell).await,
        Work::Recovery(which) => recover(*which, ports, asker, tell).await,
        Work::Restore { .. } => restore(work, ports, asker, space, stop, tell).await,
        Work::Repair { .. } => repair(work, ports, asker, space, stop, tell).await,
    }
}

/// Goes on until it is done or told to stop, when the one who asked may.
async fn until<T, F: Future<Output = Result<T, ProblemCode>>>(
    work: &Work,
    asker: Asker<'_>,
    stop: &Stop,
    begin: impl FnOnce() -> F,
) -> Result<T, Ending> {
    if work.needs_permit() && asker.permit.is_none() {
        return Err(Ending::Failed(ProblemCode::Refused));
    }
    // What begins it can hold a lot, and what a future takes with it by value is on the stack once more.
    let mut begin = Some(begin);
    let begin = || begin.take().unwrap_or_else(|| unreachable!("it begins once"))();
    match stop.race(begin).await {
        Err(_) => Err(Ending::Stopped),
        Ok(done) => done.map_err(Ending::Failed),
    }
}

impl Work {
    fn needs_permit(&self) -> bool {
        use oxiflipper_protocol::oxi::Effect;
        oxiflipper_ui::Work::effect(self) > Effect::Listens
    }
}

const fn code_of(reason: Reason) -> ProblemCode {
    match reason {
        Reason::NoRoom(_) => ProblemCode::Full,
        Reason::NotWhole | Reason::Damaged => ProblemCode::Invalid,
        Reason::TooOld(_) => ProblemCode::Unsupported,
        _ => ProblemCode::Failed,
    }
}
