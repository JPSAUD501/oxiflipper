// SPDX-License-Identifier: GPL-3.0-only

//! The [`Line`] of a work in a trial that has only one area, and so a runner for what that finds.

use core::{
    mem::MaybeUninit,
    ptr::NonNull,
    task::{Context, Poll, ready},
};

use oxiflipper_app::{Progress, Tell};
use oxiflipper_firmware_modules::{Lent, Line, Seen};
use oxiflipper_ui::{Area, Label, sort};

pub struct Straight<'r, A: Area>(pub Tell<'r, A::Found>);

impl<A: Area> Line for Straight<'_, A> {
    fn change(&self, _: &mut dyn FnMut(Seen<'_>)) {}

    fn poll_place(&self, cx: &mut Context<'_>, to: &mut dyn FnMut(Lent<'_>)) -> Poll<()> {
        ready!(self.0.poll_fact(cx, &mut None));
        let (mut found, mut is_there) = (MaybeUninit::<A::Found>::uninit(), false);
        let label = const { Label::of::<A, sort::Found>() };
        // SAFETY: the place is as large as the label says, and nobody else has it.
        to(unsafe { Lent::place(NonNull::from(&mut found).cast(), label, &mut is_there) });
        // SAFETY: whoever fills the place says so.
        self.0.poll_fact(cx, &mut is_there.then(|| unsafe { found.assume_init() }))
    }

    fn progress(&self, Progress { done, total }: Progress) {
        self.0.progress(done, total);
    }
}
