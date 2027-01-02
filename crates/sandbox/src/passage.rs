// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::Cell, future::poll_fn, task::Poll};

use oxiflipper_ports::WakerSlot;

use crate::Bell;

/// How the memory that the code of the screens is in goes to an app, and comes back. The code of a screen that opens apps
/// and the largest apps do not fit in there together. Whoever opens one asks for it, and
/// [`catch_up`](crate::catch_up) answers for the shell.
#[derive(Default)]
pub struct Passage {
    step: Cell<Step>,
    asker: WakerSlot,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Step {
    #[default]
    Screens,
    Wanted,
    Given,
    /// The app is gone, and the shell does not know it yet.
    Back,
    /// What is on waits for its code.
    OnItsWay,
}

/// For as long as an app has it. Dropping this gives it back, and so does [`Lent::back`], which also waits for the screen.
pub struct Lent<'a> {
    passage: &'a Passage,
    bell: &'a Bell,
}

impl Passage {
    pub const fn new() -> Self {
        Self { step: Cell::new(Step::Screens), asker: WakerSlot::new() }
    }

    /// Comes back once the code of the screens is gone. `bell` is what the shell hears.
    pub async fn lent<'a>(&'a self, bell: &'a Bell) -> Lent<'a> {
        let lent = Lent { passage: self, bell };
        self.step.set(Step::Wanted);
        bell.ring();
        self.until(Step::Given).await;
        lent
    }

    async fn until(&self, step: Step) {
        poll_fn(|cx| {
            self.asker.register(cx.waker());
            if self.step.get() == step { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    pub(crate) fn step(&self) -> Step {
        self.step.get()
    }

    pub(crate) fn goes_to(&self, step: Step) {
        self.step.set(step);
        self.asker.wake();
    }
}

impl Lent<'_> {
    /// Comes back when the screen that is on has its code again, so that it hears how the app ended.
    pub async fn back(self) {
        let passage = self.passage;
        drop(self);
        passage.until(Step::Screens).await;
    }
}

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        self.passage.step.set(Step::Back);
        self.bell.ring();
    }
}
