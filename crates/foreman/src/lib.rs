// SPDX-License-Identifier: GPL-3.0-only

//! Between the shell, which knows what is wanted, and the tasks that do it.
//!
//! The shell gives each work once and says for how long somebody wants it. The [runners](Runners) start and stop what they
//! are told. The [`Foreman`] is what joins the two:
//!
//! - **Who has the shell** hears the [`news`](Foreman::news), passes each on, and makes a [`round`](Foreman::round) after
//!   every key, every tick and every piece of news.
//! - **Who has the drivers** [works](Foreman::work): one task for the front, and one for each place beside it.

#![no_std]
#![forbid(unsafe_code)]

use core::{
    array,
    cell::Cell,
    future::poll_fn,
    task::{Context, Poll},
};

use oxiflipper_app::{End, InUse, Job, News, Runners, Why};
use oxiflipper_ports::Clock;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{By, Ending, Memory, OnLine, Order, Registry, Shell, System, Told, Work};

/// The job that is being done, for whoever does it.
pub type Running<'f, R, const FACTS: usize> =
    oxiflipper_app::Running<'f, Order<<R as Registry>::Work>, <R as Registry>::Found, FACTS>;

/// `R` is the areas of the device, up to `FACTS` things that a job found wait for somebody to look, and there are `SIDES`
/// places beside the front.
pub struct Foreman<R: Registry, const FACTS: usize, const SIDES: usize> {
    runners: Runners<Order<R::Work>, R::Found, FACTS, SIDES>,
    front: Cell<Option<Ending>>,
    beside: [Side; SIDES],
    /// The number of the last job.
    last: Cell<u32>,
}

struct Side {
    by: Cell<By>,
    ending: Cell<Option<Ending>>,
}

/// Where a job goes on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    Front,
    /// In this place beside it.
    Beside(usize),
}

/// What a job says, for [`Shell::tell`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Heard<F> {
    pub number: u32,
    pub told: Told<F>,
    /// It went on beside, and what the person opened needs what it had. Nobody stopped it, so it begins again when there is
    /// room.
    pub gave_way: bool,
}

impl<R: Registry + OnLine<0>, const FACTS: usize, const SIDES: usize> Default for Foreman<R, FACTS, SIDES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Registry + OnLine<0>, const FACTS: usize, const SIDES: usize> Foreman<R, FACTS, SIDES> {
    pub fn new() -> Self {
        Self {
            runners: Runners::new(),
            front: Cell::new(None),
            beside: array::from_fn(|_| Side { by: Cell::new(By::Person), ending: Cell::new(None) }),
            last: Cell::new(0),
        }
    }

    /// A number that no job had.
    pub fn number(&self) -> u32 {
        self.last.set(self.last.get().wrapping_add(1).max(1));
        self.last.get()
    }

    /// Stops the job in front that nobody wants any more, and begins the one that somebody wants now.
    ///
    /// What a person asks for gets its room from what goes on beside it, and nobody is asked what to close. A program never
    /// pushes aside what the person has there: it hears that the device is busy.
    pub fn round<M: Memory>(&self, shell: &mut Shell<System<R, M>>) {
        if let Err((number, ending)) = self.look_for_a_job(shell) {
            shell.tell(number, Told::Over(ending));
        }
    }

    /// Apart, because the job is moved about in here, and what the shell does when it is told of one is deep enough by
    /// itself.
    #[inline(never)]
    fn look_for_a_job<M: Memory>(&self, shell: &mut Shell<System<R, M>>) -> Result<(), (u32, Ending)> {
        let front = self.runners.front();
        if let Some(number) = front
            && !shell.wants(number)
        {
            self.runners.stop(number, if shell.ends_at_once() { Why::Person } else { Why::LetGo });
        }
        // Asked in any case, because the shell keeps a short press for when there is room.
        let Some(order) = shell.order(|_| front.is_none().then(|| self.number())) else { return Ok(()) };
        let number = order.number;
        let order = shell.whole(order).ok_or((number, Ending::Stopped))?;
        let needs = order.work.needs();
        let is_the_persons = |side: usize| self.beside[side].by.get() == By::Person;
        let is_refused = order.by == By::Agent && self.runners.in_the_way(needs).any(|(side, _)| is_the_persons(side));
        let job = Job { number, effect: order.work.effect(), needs, work: order };
        if is_refused || self.runners.start_over(job).is_err() {
            return Err((number, Ending::Failed(ProblemCode::Busy)));
        }
        Ok(())
    }

    /// Begins this in a place beside the front. It takes nothing from anybody.
    pub fn start_beside(&self, side: usize, order: Order<R::Work>) -> Result<(), InUse> {
        let by = order.by;
        let job = Job { number: order.number, effect: order.work.effect(), needs: order.work.needs(), work: order };
        self.runners.start_beside(side, job)?;
        self.beside[side].by.set(by);
        Ok(())
    }

    /// See [`Runners::stop`].
    pub fn stop(&self, number: u32, why: Why) -> bool {
        self.runners.stop(number, why)
    }

    /// See [`Runners::front`].
    pub fn front(&self) -> Option<u32> {
        self.runners.front()
    }

    pub fn beside(&self, side: usize) -> Option<u32> {
        self.runners.beside(side)
    }

    /// Waits for what any of the jobs says.
    pub async fn news(&self) -> Heard<R::Found> {
        poll_fn(|cx| self.poll_news(cx)).await
    }

    /// Apart, for the same reason as the job that begins.
    #[inline(never)]
    pub fn poll_news(&self, cx: &mut Context<'_>) -> Poll<Heard<R::Found>> {
        // Once the end was taken, its place is free.
        let beside: [_; SIDES] = array::from_fn(|side| self.runners.beside(side));
        self.runners.poll_news(cx).map(|(number, news)| {
            let told = match news {
                News::Fact(what) => Told::Found(what),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(End { why, .. }) => {
                    let side = beside.iter().position(|other| *other == Some(number));
                    let ending = side.map_or(&self.front, |side| &self.beside[side].ending).take();
                    let gave_way = why == Some(Why::GaveWay);
                    return Heard { number, told: Told::Over(ending_of(ending, why)), gave_way };
                }
            };
            Heard { number, told, gave_way: false }
        })
    }

    /// Does the jobs of this spot, one after the other. `does` gives how each one ended, and what it borrowed is free
    /// before anybody hears of that. One that does not stop when it is told to is dropped where it is.
    pub async fn work(
        &self,
        spot: Spot,
        clock: &dyn Clock,
        mut does: impl AsyncFnMut(&Running<'_, R, FACTS>, &Order<R::Work>) -> Ending,
    ) -> ! {
        loop {
            let ((running, order), ending) = match spot {
                Spot::Front => (self.runners.next().await, &self.front),
                Spot::Beside(side) => (self.runners.next_beside(side).await, &self.beside[side].ending),
            };
            ending.set(running.run(clock, || does(&running, &order)).await);
        }
    }
}

/// What the job says of itself counts, except that the link knows better why it stopped one.
fn ending_of(ending: Option<Ending>, why: Option<Why>) -> Ending {
    match (ending, why) {
        (Some(Ending::Failed(code)), _) | (_, Some(Why::Link(code))) => Ending::Failed(code),
        (ending, _) => ending.unwrap_or(Ending::Stopped),
    }
}
