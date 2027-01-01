// SPDX-License-Identifier: GPL-3.0-only

//! The [`Line`] of a work in a trial that has only one area, and so a runner for what that finds.

use core::task::{Context, Poll, ready};

use oxiflipper_app::{Progress, Tell};
use oxiflipper_firmware_modules::{Lent, Line, Seen};
use oxiflipper_ui::{Area, sort};

pub struct Straight<'r, A: Area>(pub Tell<'r, A::Found>);

impl<A: Area> Line for Straight<'_, A> {
    fn change(&self, _: Lent<'_>) {}

    fn poll_found(&self, cx: &mut Context<'_>, found: Option<Seen<'_>>) -> Poll<()> {
        ready!(self.0.poll_fact(cx, &mut None));
        self.0.poll_fact(cx, &mut found.and_then(Seen::copy::<A, sort::Found>))
    }

    fn progress(&self, Progress { done, total }: Progress) {
        self.0.progress(done, total);
    }
}
