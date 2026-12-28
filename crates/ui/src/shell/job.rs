// SPDX-License-Identifier: GPL-3.0-only

//! A job that takes more than one work. An area whose code comes in parts opens a file with one of them, and does with
//! another what a person or a program wanted with it. The next work goes on with what the first one was let do, and nobody
//! is asked again. It needs a screen that says so the whole time: see [`Nature::is_one_job`](crate::Nature::is_one_job).

use oxiflipper_protocol::oxi::Effect;

use super::{Does, Given, Shell};
use crate::{
    app::App,
    work::{By, Place, Work as _},
};

/// The part of a job that did not begin yet, after a work of it was over.
#[derive(Clone, Copy)]
pub(super) struct Rest {
    /// There is one when a program asked for it by name. It hears of one job, however many works that takes.
    number: Option<u32>,
    by: By,
    place: Place,
    /// Nothing stronger than this comes of it.
    pub lets: Effect,
}

impl Rest {
    pub const fn by(&self) -> By {
        self.by
    }

    pub const fn number(&self) -> Option<u32> {
        self.number
    }
}

impl<A: App> Shell<A> {
    /// Whether this job is not over yet. After [`Told::Over`](crate::Told::Over) there may be another work of it, which
    /// comes from [`Shell::order`] with the same number, or the code of its last screen is still on its way. Whoever has
    /// the request of a program answers it with [`Shell::found`] once this is false.
    pub fn is_unfinished(&mut self, number: u32) -> bool {
        self.forget_rest();
        self.rest.is_some_and(|rest| rest.number == Some(number))
            || self.given.as_ref().is_some_and(|given| given.number == number)
    }

    /// What this work is the next one of, when it may begin by itself.
    pub(super) fn rest_with(&self, work: &A::Work) -> Option<Rest> {
        self.rest.filter(|rest| rest.place == self.app.place() && work.effect() <= rest.lets)
    }

    /// Whether this is one of a job in which something may be sent.
    pub(super) fn is_in_what_sends(&self) -> bool {
        let place = self.app.place();
        let is_let = |of: Place, lets: Effect| of == place && lets >= Effect::Sends;
        self.app.nature().is_one_job
            && (self.rest.is_some_and(|rest| is_let(rest.place, rest.lets))
                || self.given.as_ref().is_some_and(|given| is_let(given.place, given.lets)))
    }

    /// Whether a job of a program is between two of its works on the screen that is on.
    pub(super) fn is_in_job_of_program(&self) -> bool {
        let is_its = |of: Place, by: By| of == self.app.place() && by == By::Agent;
        self.app.nature().is_one_job
            && (self.rest.is_some_and(|rest| rest.number.is_some() && is_its(rest.place, rest.by))
                || self.given.as_ref().is_some_and(|given| given.is_by_name && is_its(given.place, given.by)))
    }

    /// A key that sends began something that comes before that, such as to open the file.
    pub(super) fn begins_before(&mut self, does: Does, by: By) {
        if does.sends && self.app.nature().is_one_job {
            self.rest = Some(Rest { number: None, by, place: self.app.place(), lets: Effect::Sends });
        }
    }

    /// A work is over. Whether there is more is known once its screen has heard that.
    pub(super) fn leaves_rest(&mut self, given: &Given<A::Work>) {
        let Given { is_by_name, by, place, lets, .. } = *given;
        self.rest = self.rest.or(Some(Rest { number: is_by_name.then_some(given.number), by, place, lets }));
    }

    /// Nothing more comes of it when its screen has nothing else to do, or is not there any more.
    pub(super) fn forget_rest(&mut self) {
        let Some(rest) = self.rest else { return };
        let is_there = || rest.place == self.app.place() && self.app.nature().is_one_job && self.app.work().is_some();
        let is_refused = rest.by == By::Agent && self.refused.is_some();
        if is_refused || !self.is_opening() && !is_there() {
            self.rest = None;
        }
    }
}
