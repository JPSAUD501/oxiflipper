// SPDX-License-Identifier: GPL-3.0-only

//! Plain code that waits where it stands.
//!
//! A job that is made of `async` functions which call each other has the code of every one of them as often as somebody waits
//! for it, and the memory of the largest of them in the place of each. Where there is much of it, plain functions on a
//! stack of their own take less of both. What they wait for is still a future, a small one each time.

use core::future::Future;
use core::pin::pin;
use core::task::{Context, Poll};

use oxiflipper_storage::File;

use crate::{Ask, Card, Missed, Stop, Stopped};

/// A stack that can be left in the middle of a function, and gone on with later.
pub trait Here {
    /// Stands still until this is ready, and lets the other tasks run meanwhile. It fails when whoever wanted the work went
    /// away: then everything that is asked for after that fails at once too, and the functions come to their end.
    fn stand(&self, poll: &mut dyn FnMut(&mut Context<'_>) -> Poll<()>) -> Result<(), Stopped>;

    /// Asks the card from here, with [`plain::ask`](crate::ask). What stands here can be code that was loaded, and so it
    /// does not bring that along.
    fn ask(&self, stop: &Stop, card: &dyn Card, ask: &mut Ask<'_>, opened: Option<&mut File>) -> Result<(), Missed>;
}

/// Whoever has one such stack for all that is short. See the firmware's `errand`.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Errands {
    /// Runs this there when it is its turn, until it is over or `stop` says so.
    async fn run<T>(&self, stop: &Stop, work: impl FnOnce(Stand<'_>) -> T) -> T;
}

/// Where a job stands, and what tells it to stop.
#[derive(Clone, Copy)]
pub struct Stand<'s> {
    here: &'s dyn Here,
    stop: &'s Stop,
}

impl<'s> Stand<'s> {
    pub const fn new(here: &'s dyn Here, stop: &'s Stop) -> Self {
        Self { here, stop }
    }

    pub const fn stop(self) -> &'s Stop {
        self.stop
    }

    /// The same place for work that something else stops, or nothing.
    pub const fn with<'t>(self, stop: &'t Stop) -> Stand<'t>
    where
        's: 't,
    {
        Stand { here: self.here, stop }
    }

    /// Waits for something, and drops it when it is time to stop.
    pub fn wait<F: Future>(self, future: F) -> Result<F::Output, Stopped> {
        let (mut future, mut done) = (pin!(future), None);
        self.stands(&mut |cx| future.as_mut().poll(cx).map(|one| done = Some(one)))?;
        done.ok_or(Stopped)
    }

    /// Waits for something, and does something else meanwhile: that is called until it has no more to do, and the others get
    /// a turn after each time.
    pub fn wait_beside<F: Future>(self, future: F, beside: &mut dyn FnMut() -> bool) -> Result<F::Output, Stopped> {
        let (mut future, mut done, mut has_more) = (pin!(future), None, true);
        self.stands(&mut |cx| {
            if done.is_none()
                && let Poll::Ready(one) = future.as_mut().poll(cx)
            {
                done = Some(one);
            }
            if has_more {
                has_more = beside();
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            if done.is_some() { Poll::Ready(()) } else { Poll::Pending }
        })?;
        done.ok_or(Stopped)
    }

    /// The same for what has to be done also when it is time to stop, such as to close what was open.
    pub fn end<F: Future>(self, future: F) -> Result<F::Output, Stopped> {
        let (mut future, mut done) = (pin!(future), None);
        self.here.stand(&mut |cx| future.as_mut().poll(cx).map(|one| done = Some(one)))?;
        done.ok_or(Stopped)
    }

    pub(crate) fn ask(self, card: &dyn Card, ask: &mut Ask<'_>, opened: Option<&mut File>) -> Result<(), Missed> {
        self.here.ask(self.stop, card, ask, opened)
    }

    /// Lets the others have a turn.
    pub fn breathe(self) -> Result<(), Stopped> {
        let mut is_next = false;
        self.here.stand(&mut |cx| {
            if core::mem::replace(&mut is_next, true) {
                return Poll::Ready(());
            }
            cx.waker().wake_by_ref();
            Poll::Pending
        })
    }

    fn stands(self, poll: &mut dyn FnMut(&mut Context<'_>) -> Poll<()>) -> Result<(), Stopped> {
        self.here.stand(&mut |cx| if self.stop.poll_stopped(cx).is_ready() { Poll::Ready(()) } else { poll(cx) })?;
        if self.stop.is_stopped() { Err(Stopped) } else { Ok(()) }
    }
}
