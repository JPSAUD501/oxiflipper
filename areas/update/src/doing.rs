// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, with the ports of the device. It is plain code that waits where it stands, so each of
//! these needs a stack: see [`Stand`].

use oxiflipper_app::Tell;
use oxiflipper_packages::{Asker, Ports};
use oxiflipper_ports::{Missed, PlainFiles, Stand, Stopped};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::{Ending, Work as _, card_code};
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

/// What a work is done with.
#[derive(Clone, Copy)]
pub struct Doing<'d> {
    pub ports: Ports<'d>,
    pub asker: Asker<'d>,
    /// Where it stands, and what tells it to stop.
    pub here: Stand<'d>,
    pub tell: &'d Tell<'d, Found>,
}

/// Does a work to its end, or until it is told to stop. There is one [`Workspace`], and it is lent for as long as this
/// goes on. A device that lends it only to who needs it, or that has no room for all of this at once, calls the one that
/// this calls.
pub fn work(work: &Work, doing: Doing<'_>, space: &mut Workspace) -> Ending {
    match work {
        Work::Look | Work::Describe { .. } | Work::News { .. } | Work::Last | Work::Page { .. } => look(work, doing),
        Work::Backups | Work::Save { .. } => keep(work, doing),
        Work::WaitForCable => wait_for_cable(doing),
        Work::Check { .. } | Work::Install { .. } => install(work, doing, space),
        Work::Recovery(which) => recover(*which, doing),
        Work::Restore { .. } => restore(work, doing, space),
        Work::Repair { .. } => repair(work, doing, space),
    }
}

/// Anything but a work that came to its end.
type Until<T> = Result<T, Ending>;

impl<'d> Doing<'d> {
    const fn files(&self) -> PlainFiles<'d> {
        PlainFiles::new(self.ports.card, self.here)
    }

    /// What only reads needs nobody's yes.
    fn is_allowed(&self, work: &Work) -> Until<()> {
        if work.effect() > Effect::Listens && self.asker.permit.is_none() {
            return Err(Ending::Failed(ProblemCode::Refused));
        }
        Ok(())
    }

    /// In a call of its own, or each thing that is found would have its place on the stack of whoever goes on after it.
    #[inline(never)]
    fn says(&self, found: Found) -> Until<()> {
        self.here.wait(self.tell.fact(found)).map_err(|Stopped| Ending::Stopped)
    }

    /// How it ended. Whatever went wrong after it was told to stop went wrong because of that.
    fn ended(&self, done: Until<()>) -> Ending {
        match done {
            Ok(()) => Ending::Done,
            Err(_) if self.here.stop().is_stopped() => Ending::Stopped,
            Err(ending) => ending,
        }
    }
}

/// How a work ends that missed this.
fn missed(missed: Missed) -> Ending {
    match missed {
        Missed::Stopped => Ending::Stopped,
        Missed::Card(error) => Ending::Failed(card_code(error)),
    }
}

fn because_of(reason: Reason) -> Ending {
    Ending::Failed(match reason {
        Reason::NoRoom(_) => ProblemCode::Full,
        Reason::NotWhole | Reason::Damaged => ProblemCode::Invalid,
        Reason::TooOld(_) => ProblemCode::Unsupported,
        _ => ProblemCode::Failed,
    })
}
