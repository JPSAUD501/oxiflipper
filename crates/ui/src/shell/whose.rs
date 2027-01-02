// SPDX-License-Identifier: GPL-3.0-only

//! Whose each thing is that goes on, and the one way in which a program loses all of it. Nobody works it out from who
//! acted last: a command and a job have it with them, and what goes on by itself has it with the area where it does.

use oxiflipper_protocol::oxi::ProblemCode;

use super::{App, Change, DEEPEST, End, Says, Shell};
use crate::work::{By, Place, is_same, needs_permit};

/// Who asked for what goes on by itself in each open area, by the number of its opening. Nobody does where the person
/// stopped the program that asked for it, and there it ends as soon as it would go on.
pub struct Askers([(u32, Option<By>); Place::MOST]);

impl Askers {
    /// The first screen is there when the device starts, and nobody has to open it.
    pub const NONE: Self = Self([(0, Some(By::Person)); _]);

    /// What nothing is known of came by itself, and is for the person.
    pub(super) fn of(&self, place: Place) -> Option<By> {
        let known = self.0.get(place.index()).filter(|(opening, _)| *opening == place.opening);
        known.map_or(Some(By::Person), |(_, by)| *by)
    }

    fn set(&mut self, place: Place, by: By) {
        if let Some(asker) = self.0.get_mut(place.index()) {
            *asker = (place.opening, Some(by));
        }
    }

    fn forget_program(&mut self) {
        self.0.iter_mut().for_each(|(_, by)| *by = by.filter(|by| *by == By::Person));
    }
}

/// What there was before a touch.
pub struct Before<W> {
    pub place: Place,
    pub work: Option<W>,
}

impl<A: App> Shell<A> {
    pub(super) fn before(&self) -> Before<A::Work> {
        Before { place: self.app.place(), work: self.app.work() }
    }

    /// Who asked for what goes on by itself on this screen.
    pub(super) fn asker(&self) -> Option<By> {
        self.askers.of(self.app.place())
    }

    /// Whether something goes on here that needs no permit, so that no touch has to begin it.
    fn goes_on_by_itself(&self) -> bool {
        self.app.work().is_some_and(|work| !needs_permit(&work))
    }

    /// The work that there was before is still the one of the screen.
    #[inline(never)]
    pub(super) fn goes_on_from(&self, before: &Before<A::Work>) -> bool {
        before.work.as_ref().zip(self.app.work()).is_some_and(|(before, now)| is_same(before, &now))
    }

    /// Something was touched or opened by this one. What began to go on by itself with that is theirs. What was there
    /// before is not, and neither is what comes back from under what is over: it stays with who first asked for it.
    pub(super) fn asked(&mut self, by: By, before: &Before<A::Work>, change: Change) {
        let place = self.app.place();
        let is_theirs = if place != before.place {
            change == Change::Opened
        } else if change == Change::Opened {
            self.goes_on_by_itself()
        } else {
            let was_over = change == Change::Returned || before.work.as_ref().is_some_and(needs_permit);
            !was_over && self.goes_on_by_itself() && !self.goes_on_from(before)
        };
        if is_theirs {
            self.askers.set(place, by);
            // The same job goes on for another one from here on, so it ends with them.
            if let Some(given) = &mut self.given
                && given.place == place
                && !needs_permit(&given.work)
            {
                given.by = by;
            }
            // It may still wait for the job before it.
            if let Some(pending) = &mut self.pending
                && !pending.is_command
                && !needs_permit(&pending.work)
            {
                pending.by = by;
            }
        }
    }

    /// Whether a program is doing something for the person, or just did. The picture says so, and Back stops it.
    pub(super) fn is_acting(&self) -> bool {
        self.typed.is_some() || self.is_acting_here()
    }

    /// The same for the screens, without the command line on the cable, which uses none of them.
    fn is_acting_here(&self) -> bool {
        self.acted.is_some()
            || self.is_lent_in_front()
            || self.is_beside_acting()
            || self.opens_for_program()
            || self.pending.as_ref().is_some_and(|pending| pending.by == By::Agent)
            || (!self.is_covered() || self.works_locked())
                && self.asker() == Some(By::Agent)
                && self.goes_on_by_itself()
            || self
                .given
                .as_ref()
                .is_some_and(|given| given.by == By::Agent && needs_permit(&given.work) && self.is_going_on(given))
    }

    /// Back goes down. It stops the program that acts, with all that it has here, and none does anything for
    /// [`REFUSED_FOR`](crate::REFUSED_FOR) after that. It says whether one acted: then this Back is spent, and does not
    /// leave the screen too. On the lock it is not: it is the only way to open that.
    ///
    /// All of that is over when this returns. So no later Back finds anything of the program that would spend it again.
    pub(super) fn stop_program(&mut self) -> bool {
        if self.take_lent_back() {
            return true;
        }
        // What breaks when it stops halfway goes on, but not what still waits for the job before it.
        let works = !self.is_covered() || self.works_locked();
        if works && self.area_says() == Says::Critical && self.pending.is_none() {
            return false;
        }
        let (was_acting, was_here, before) = (self.is_acting(), self.is_acting_here(), self.before());
        if was_acting {
            (self.refused, self.acted, self.is_stale) = (Some(self.now), None, true);
            // The program may have changed the screen just now, and the person already answers that.
            self.fingers.guards.listen();
        }
        self.typed = None;
        self.take_from_program();
        // What a touch began ends here, and so does what the person does on the screen that the program used: whoever hits
        // Back wants that. What came from under what is over now goes on.
        let is_same = self.app.place() == before.place && self.app.work() == before.work;
        // An app with a screen of its own sends without a work.
        let is_at_it = before.work.is_some() || self.area_says().is_sending();
        if was_here && is_same && is_at_it && works {
            self.answered = None;
            self.stop_here();
        }
        // On a question it is a no as well.
        let is_a_no = self.guests.is_on() && self.screen_says().goes_on();
        was_acting && !self.is_locked() && !is_a_no
    }

    /// Ends all that a program has here, in one step: its command that nobody took yet, its job, and what would go on by
    /// itself on every screen that is open for it. What it already had sent goes out whole. A command of the person does
    /// not wait any longer for a job to end, either.
    pub(super) fn take_from_program(&mut self) {
        self.pending = None;
        self.take_sides_from_program();
        if self.opens_for_program() {
            self.gives_up(ProblemCode::StoppedByPerson);
        }
        self.askers.forget_program();
        self.rest = self.rest.filter(|rest| rest.by() != By::Agent);
        if let Some(given) = self.given.as_mut().filter(|given| given.by == By::Agent) {
            given.is_wanted = false;
        }
        self.follow(Change::Stay);
    }

    /// Stops what goes on by itself for nobody, on the screen that is on and on those that come from under it. Then the
    /// screen is the person's. It says whether there was anything to stop.
    pub(super) fn end_what_nobody_asks_for(&mut self) -> bool {
        let mut has_ended = false;
        for _ in 0..DEEPEST {
            if self.asker().is_some() {
                return has_ended;
            }
            if !self.goes_on_by_itself() {
                // It may be under a question, or under what says how that ended.
                let nature = self.app.nature();
                if nature.says != Says::Asking && !matches!(nature.end, Some(End::Screen(_))) {
                    self.askers.set(self.app.place(), By::Person);
                }
                return has_ended;
            }
            self.with(A::stop);
            has_ended = true;
        }
        self.with(A::home);
        // It begins anew there, as when the device starts: what reads its rows comes from no program.
        self.askers.set(self.app.place(), By::Person);
        true
    }
}
