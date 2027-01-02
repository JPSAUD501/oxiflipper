// SPDX-License-Identifier: GPL-3.0-only

//! Between the shell, which knows what is wanted, and the tasks that do it.
//!
//! The shell gives each work once and says for how long somebody wants it. The [runners](Runners) start and stop what they
//! are told. The [`Foreman`] is what joins the two:
//!
//! - **Who has the shell** makes a [round](Foreman::round_with) after every key, every tick and every piece of
//!   [`news`](Foreman::news), which it lets the foreman [`hear`](Foreman::hear) first.
//! - **Who has the drivers** [works](Foreman::work_with): one task for the front, and one for each [`Side`].
//! - **Who [numbers](Numbers) the jobs** hears how each of them ended.

#![no_std]
#![forbid(unsafe_code)]

mod numbers;
mod side;

use core::{
    array,
    cell::Cell,
    future::poll_fn,
    task::{Context, Poll},
};

pub use numbers::{BESIDE, Counting, Numbers};
use oxiflipper_app::{End, Job, News, Runners, Why};
use oxiflipper_ports::Clock;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Beside, By, Ending, Memory, Order, Place, Registry, Shell, Ticket, Told, WithSystem, Work};
pub use side::Side;
use side::Taken;

/// The job that is being done, for whoever does it.
pub type Running<'f, R, M, const FACTS: usize> =
    oxiflipper_app::Running<'f, Order<<M as Memory>::Work<R>>, <M as Memory>::Found<R>, FACTS>;

/// `R` is the areas of the device and `M` is where they are, which says how a work and what it found get from one side to
/// the other. Up to `FACTS` things that a job found wait for somebody to look, and there are `SIDES` places beside the
/// front: all of [`Side::ALL`], or none.
pub struct Foreman<R: Registry, M: Memory, const FACTS: usize, const SIDES: usize> {
    runners: Runners<Order<M::Work<R>>, M::Found<R>, FACTS, SIDES>,
    front: Desk<M::Held<R>>,
    beside: [Desk<M::Held<R>>; SIDES],
    /// The number of the last job, where nobody else numbers them.
    last: Cell<u32>,
}

/// What there is to know of the job in one place until its end was heard.
struct Desk<H> {
    given: Cell<Option<Given>>,
    /// What its area lent it. It is here before the job begins and after it is over, so that one which never began, or was
    /// dropped halfway, gives it back as well.
    held: Cell<Option<H>>,
    has_begun: Cell<bool>,
    ending: Cell<Option<Ending>>,
}

/// To whom an order was given.
#[derive(Clone, Copy)]
struct Given {
    number: u32,
    by: By,
    place: Place,
    beside: Option<Beside>,
}

impl<H> Desk<H> {
    const fn new() -> Self {
        Self { given: Cell::new(None), held: Cell::new(None), has_begun: Cell::new(false), ending: Cell::new(None) }
    }

    fn is_given(&self, is_it: impl FnOnce(&Given) -> bool) -> bool {
        self.given.get().as_ref().is_some_and(is_it)
    }
}

impl Given {
    const fn of<W>(order: &Order<W>) -> Self {
        let Order { number, by, place, beside, .. } = *order;
        Self { number, by, place, beside }
    }
}

/// Where a job goes on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    Front,
    Beside(Side),
}

/// What a job says, for [`Foreman::hear`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Heard<F> {
    pub number: u32,
    pub told: Told<F>,
    /// It went on beside the front and is over because the one in front needs what it had.
    pub gave_way: bool,
}

impl<R: Registry, M: Memory, const FACTS: usize, const SIDES: usize> Default for Foreman<R, M, FACTS, SIDES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Registry, M: Memory, const FACTS: usize, const SIDES: usize> Foreman<R, M, FACTS, SIDES> {
    pub fn new() -> Self {
        Self {
            runners: Runners::new(),
            front: Desk::new(),
            beside: array::from_fn(|_| Desk::new()),
            last: Cell::new(0),
        }
    }

    /// Makes each job do what the shell wants by now: another value of its work, or its end. Then it begins what somebody
    /// wants and has room.
    ///
    /// What a person asks for in front gets its room from what goes on beside it, and nobody is asked what to close. A
    /// program never pushes aside what the person has there: it hears that the device is busy. What the shell wants beside
    /// the front takes nothing from anybody, and waits until its place and its parts of the device are free.
    pub fn round_with<A: WithSystem<R, M>>(&self, shell: &mut Shell<A>, numbers: &mut impl Numbers<A>) {
        const { assert!(SIDES == Side::ALL.len(), "each place beside the front has to be there") }
        for spot in [Spot::Front].into_iter().chain(Side::ALL.map(Spot::Beside)) {
            self.look_after(spot, shell);
        }
        // One that a program asked for goes first, and the one of the screen does not wait for the next round then.
        for _ in 0..2 {
            let Some(order) = numbers.order(shell) else { break };
            self.begin(order, shell, numbers);
        }
        while let Some(order) = shell.order_beside(|beside, work| {
            let (side, _) = Side::of(beside);
            let has_room = self.beside(side).is_none() && self.runners.lend(work.needs()).is_ok();
            has_room.then(|| numbers.number_beside())
        }) {
            self.begin(order, shell, numbers);
        }
    }

    fn look_after(&self, spot: Spot, shell: &mut Shell<impl WithSystem<R, M>>) {
        let Some(number) = self.at(spot) else { return };
        // It goes first, because what is wanted now may be the same work with another value.
        if let Some(order) = shell.change(number) {
            let given = Given::of(&order);
            match shell.whole(order) {
                Ok(order) => {
                    // The person may have made it theirs.
                    self.desk(spot).given.set(Some(given));
                    self.runners.change(number, order);
                }
                // It does not go on with what nobody wants any more.
                Err(Ending::Failed(code)) => _ = self.runners.stop(number, Why::Link(code)),
                Err(_) => {}
            }
        }
        self.end_unwanted(spot, number, shell);
    }

    fn end_unwanted(&self, spot: Spot, number: u32, shell: &mut Shell<impl WithSystem<R, M>>) {
        if !shell.wants(number) {
            // Only what is in front goes on for as long as a key is down.
            let is_let_go = spot == Spot::Front && !shell.ends_at_once();
            self.runners.stop(number, if is_let_go { Why::LetGo } else { Why::Person });
        }
    }

    fn begin<A: WithSystem<R, M>>(&self, order: Order<Ticket>, shell: &mut Shell<A>, numbers: &mut impl Numbers<A>) {
        let given = Given::of(&order);
        let spot = given.beside.map_or(Spot::Front, |beside| Spot::Beside(Side::of(beside).0));
        match self.put(spot, order, shell) {
            Ok(()) => {
                let desk = self.desk(spot);
                desk.given.set(Some(given));
                desk.has_begun.set(false);
                desk.held.set(shell.lend(given.place));
            }
            Err(ending) => numbers.tell(given.number, Told::Over(ending), shell),
        }
    }

    fn put(&self, spot: Spot, order: Order<Ticket>, shell: &mut Shell<impl WithSystem<R, M>>) -> Result<(), Ending> {
        const BUSY: Ending = Ending::Failed(ProblemCode::Busy);
        let (needs, effect) = (order.work.needs(), order.work.effect());
        let is_the_persons = |(side, _): (usize, u32)| self.beside[side].is_given(|given| given.by == By::Person);
        if spot == Spot::Front && order.by == By::Agent && self.runners.in_the_way(needs).any(is_the_persons) {
            return Err(BUSY);
        }
        let job = Job { number: order.number, effect, needs, work: shell.whole(order)? };
        let begun = match spot {
            Spot::Front => self.runners.start_over(job),
            Spot::Beside(side) => self.runners.start_beside(side as usize, job),
        };
        begun.map_err(|_| BUSY)
    }

    /// Passes on what a job says, to whoever numbers them and to the shell. After its end its area has back what it lent.
    pub fn hear<A: WithSystem<R, M>>(
        &self,
        heard: Heard<M::Found<R>>,
        shell: &mut Shell<A>,
        numbers: &mut impl Numbers<A>,
    ) {
        let Heard { number, told, gave_way } = heard;
        let Told::Over(ending) = told else { return numbers.tell(number, told, shell) };
        let desk = self.desks().find(|desk| desk.is_given(|given| given.number == number));
        let given = desk.and_then(|desk| desk.given.take());
        let taken = given.and_then(|given| given.beside).filter(|_| gave_way).map(|beside| Side::of(beside).1);
        match (taken, ending) {
            (Some(Taken::Waits), _) => shell.gave_way(number),
            // It may have come to its end all the same.
            (Some(Taken::IsRefused), Ending::Stopped) => {
                numbers.tell(number, Told::Over(Ending::Failed(ProblemCode::Busy)), shell);
            }
            _ => numbers.tell(number, told, shell),
        }
        if let Some((Given { place, .. }, held)) = given.zip(desk.and_then(|desk| desk.held.take())) {
            shell.give_back(place, held);
            // The next job of the same area may have waited for this one, and has nothing of it yet.
            let waits = |desk: &&Desk<M::Held<R>>| !desk.has_begun.get() && desk.is_given(|given| given.place == place);
            if let Some(next) = self.desks().find(waits) {
                next.held.set(shell.lend(place));
            }
        }
    }

    /// For what else takes the parts of the device, such as the commands of the cable: it borrows them here, so that it never
    /// has one together with a job.
    pub const fn runners(&self) -> &Runners<Order<M::Work<R>>, M::Found<R>, FACTS, SIDES> {
        &self.runners
    }

    /// See [`Runners::stop`].
    pub fn stop(&self, number: u32, why: Why) -> bool {
        self.runners.stop(number, why)
    }

    /// The number of the job in this place, until its end was told.
    pub fn at(&self, spot: Spot) -> Option<u32> {
        match spot {
            Spot::Front => self.front(),
            Spot::Beside(side) => self.beside(side),
        }
    }

    /// See [`Runners::front`].
    pub fn front(&self) -> Option<u32> {
        self.runners.front()
    }

    pub fn beside(&self, side: Side) -> Option<u32> {
        self.runners.beside(side as usize)
    }

    fn desks(&self) -> impl Iterator<Item = &Desk<M::Held<R>>> {
        self.beside.iter().chain([&self.front])
    }

    const fn desk(&self, spot: Spot) -> &Desk<M::Held<R>> {
        match spot {
            Spot::Front => &self.front,
            Spot::Beside(side) => &self.beside[side as usize],
        }
    }

    /// Waits for what any of the jobs says.
    pub async fn news(&self) -> Heard<M::Found<R>> {
        poll_fn(|cx| self.poll_news(cx)).await
    }

    pub fn poll_news(&self, cx: &mut Context<'_>) -> Poll<Heard<M::Found<R>>> {
        // Once the end was taken, its place is free.
        let beside: [_; SIDES] = array::from_fn(|side| self.runners.beside(side));
        self.runners.poll_news(cx).map(|(number, news)| {
            let told = match news {
                News::Fact(what) => Told::Found(what),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(End { why, .. }) => {
                    let side = beside.iter().position(|other| *other == Some(number));
                    let ending = side.map_or(&self.front, |side| &self.beside[side]).ending.take();
                    let gave_way = why == Some(Why::GaveWay);
                    return Heard { number, told: Told::Over(ending_of(ending, why)), gave_way };
                }
            };
            Heard { number, told, gave_way: false }
        })
    }

    /// Does the jobs of this spot, one after the other. `does` gets what the area of the job lent it, and gives how the job
    /// ended. What it borrowed is free before anybody hears of that. One that does not stop when it is told to is dropped
    /// where it is.
    ///
    /// An area lends what it has to one job at a time, and the first screen has nothing to lend. So one that goes on beside
    /// another job of its area may get nothing.
    pub async fn work_with(
        &self,
        spot: Spot,
        clock: &dyn Clock,
        mut does: impl AsyncFnMut(&Running<'_, R, M, FACTS>, &Order<M::Work<R>>, Option<&mut M::Held<R>>) -> Ending,
    ) -> ! {
        let desk = self.desk(spot);
        loop {
            let (running, order) = match spot {
                Spot::Front => self.runners.next().await,
                Spot::Beside(side) => self.runners.next_beside(side as usize).await,
            };
            desk.has_begun.set(true);
            let mut held = desk.held.take();
            desk.ending.set(running.run(clock, || does(&running, &order, held.as_mut())).await);
            desk.held.set(held);
        }
    }
}

/// For a firmware with nothing beside the front, nothing lent and no programs. It hears the news with [`Shell::tell`].
impl<R: Registry, M: Memory, const FACTS: usize> Foreman<R, M, FACTS, 0> {
    /// The round of [`Foreman::round_with`], for the front alone. No work there goes on with another value yet.
    pub fn round(&self, shell: &mut Shell<impl WithSystem<R, M>>) {
        if let Some(number) = self.front() {
            self.end_unwanted(Spot::Front, number, shell);
        }
        if let Some((number, ending)) = self.begin_in_front(shell) {
            shell.tell(number, Told::Over(ending));
        }
    }

    /// The number of a job that is over before it began. It is apart because the shell goes deep when it is told of an end.
    #[inline(never)]
    fn begin_in_front(&self, shell: &mut Shell<impl WithSystem<R, M>>) -> Option<(u32, Ending)> {
        let number = self.last.get().wrapping_add(1).max(1);
        // Asked in any case, because the shell keeps a short press for when there is room.
        let order = shell.order(|_| self.front().is_none().then_some(number))?;
        self.last.set(number);
        Some((number, self.put(Spot::Front, order, shell).err()?))
    }

    /// See [`Foreman::work_with`].
    pub async fn work(
        &self,
        _: Spot,
        clock: &dyn Clock,
        mut does: impl AsyncFnMut(&Running<'_, R, M, FACTS>, &Order<M::Work<R>>) -> Ending,
    ) -> ! {
        loop {
            let (running, order) = self.runners.next().await;
            self.front.ending.set(running.run(clock, || does(&running, &order)).await);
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
