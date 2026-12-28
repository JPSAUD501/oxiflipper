// SPDX-License-Identifier: GPL-3.0-only

//! What goes on behind the lock: what a radio hears for the person, where its screen says so, and the job of a program.
//!
//! The person lets each way to connect work there or not, and the link knows by which of them a program came: it refuses
//! those that may not, and stops their jobs. Here it is only the job that a program asked for by its name. What it opened
//! or pressed is what the person would see, and they see the lock.

use oxiflipper_protocol::oxi::Effect;

use super::{App, Change, DEEPEST, Device, End, Given, Says, Shell};
use crate::work::{By, Work as _, is_same};

impl<A: App> Shell<A> {
    /// Whether any program may do anything behind the lock.
    pub(super) const fn lets_programs(&self) -> bool {
        self.settings.lock.usb || self.settings.lock.bluetooth
    }

    /// Whether the work in front goes on, or would, behind the lock.
    pub(super) fn may_go_on_locked(&self) -> bool {
        self.scene.is_none() && self.opening.is_none() && (self.listens_for_person() || self.is_job_of_program())
    }

    /// Whether the screen in front listens for the person, and is one that does so behind the lock.
    pub(super) fn listens_for_person(&self) -> bool {
        self.app.nature().listens_locked
            && self.asker() == Some(By::Person)
            && self.app.work().is_some_and(|work| work.effect() == Effect::Listens)
    }

    fn is_job_of_program(&self) -> bool {
        let is_it = |given: &Given<A::Work>| {
            given.is_by_name
                && given.by == By::Agent
                && given.is_wanted
                && given.place == self.app.place()
                && self.app.work().is_some_and(|now| is_same(&given.work, &now))
        };
        self.lets_programs() && (self.given.as_ref().is_some_and(is_it) || self.is_in_job_of_program())
    }

    /// Whether one goes on there now.
    pub(super) fn works_locked(&self) -> bool {
        self.is_locked() && self.may_go_on_locked()
    }

    /// The time of its screen is over, as in [`Shell::go_on`].
    pub(super) fn go_on_locked(&mut self) {
        let since = |then| self.now.wrapping_sub(then);
        let is_due = match self.app.nature().end {
            Some(End::Screen(after)) => since(self.began) >= after,
            Some(End::Mark(after)) => since(self.changed) >= after,
            None => false,
        };
        if is_due {
            self.began = self.now;
            self.go_on_with(A::end);
        }
    }

    /// Something happened to that job. It says whether that was all of it: what the person has to answer, and what opens
    /// another area by itself, waits for them behind the lock like anything else.
    pub(super) fn change_locked(&mut self, event: impl FnOnce(&mut A, &mut Device<'_>) -> Change) -> (Change, bool) {
        let (place, is_for_person) = (self.app.place(), self.listens_for_person());
        let change = self.with(event);
        let is_its_own = change == Change::Returned || self.app.place() == place;
        if !is_its_own || self.app.nature().says == Says::Asking {
            return (change, false);
        }
        if is_for_person {
            // Whoever left it listening in a pocket wants to hear of each one, and the lock says that something is there.
            self.follow(change);
            self.is_unseen |= matches!(change, Change::Heard(_));
        } else {
            self.without_a_sound(|shell| shell.follow(change));
        }
        self.is_stale = true;
        // Nothing else goes on there after it.
        for _ in 0..DEEPEST {
            let nature = self.app.nature();
            if self.works_locked() || !nature.is_at_work() || nature.says == Says::Critical {
                break;
            }
            let change = self.with(A::stop);
            self.without_a_sound(|shell| shell.follow(change));
        }
        (change, true)
    }

    /// A locked device says with its light what a program does there, and does not vibrate in a pocket each time.
    pub(super) fn without_a_sound(&mut self, act: impl FnOnce(&mut Self)) {
        let started = self.started;
        act(self);
        if self.is_locked() {
            self.started = started;
        }
    }
}
