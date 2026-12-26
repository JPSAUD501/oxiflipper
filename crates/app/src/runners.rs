// SPDX-License-Identifier: GPL-3.0-only

use core::array;
use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_protocol::oxi::Effect;

use crate::{InUse, Job, Loan, Needs, News, Runner, Running, Why};

/// The job in front, and up to `SIDES` that go on beside it, each in a place of its own. What the shell calls a `Beside` is
/// one of these places.
///
/// Two go on together when they share no part of the device. The one in front comes first: what only listens beside it gives
/// way, and what does more, such as 5 V on a pin, keeps what it has.
pub struct Runners<W, F, const FACTS: usize, const SIDES: usize> {
    front: Runner<W, F, FACTS>,
    sides: [Runner<W, F, FACTS>; SIDES],
}

impl<W, F, const FACTS: usize, const SIDES: usize> Default for Runners<W, F, FACTS, SIDES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<W, F, const FACTS: usize, const SIDES: usize> Runners<W, F, FACTS, SIDES> {
    pub fn new() -> Self {
        Self { front: Runner::new(), sides: array::from_fn(|_| Runner::new()) }
    }

    fn all(&self) -> impl Iterator<Item = &Runner<W, F, FACTS>> {
        self.sides.iter().chain([&self.front])
    }

    /// Puts a job in front, as [`Runner::start`]. What has to give way is told to, and until it is over this is
    /// [`InUse::ByJob`] with its number: ask again after its end.
    pub fn start(&self, job: Job<W>) -> Result<(), InUse> {
        let held = || self.sides.iter().filter_map(|side| Some((side, side.holds(job.needs)?)));
        // Nothing gives way for a job that does not begin all the same.
        if let Some((_, (number, _))) = held().find(|(_, (_, effect))| *effect > Effect::Listens) {
            return Err(InUse::ByJob(number));
        }
        if let Some(number) = self.front.front() {
            return Err(InUse::ByJob(number));
        }
        let mut in_the_way = None;
        for (side, (number, _)) in held() {
            // One that did not begin is over at once.
            side.stop(number, Why::GaveWay);
            if side.holds(job.needs).is_some() {
                in_the_way = Some(number);
            }
        }
        match in_the_way {
            Some(number) => Err(InUse::ByJob(number)),
            None => self.front.start(job),
        }
    }

    /// Puts a job in front that gets what it needs from whatever goes on beside it, as what a person opens does. All of
    /// that is told to give way, and the job begins by itself once it is over. What is [`Effect::Critical`] comes to its
    /// end first.
    pub fn start_over(&self, job: Job<W>) -> Result<(), InUse> {
        let needs = job.needs;
        self.front.start(job)?;
        for (side, number) in self.in_the_way(needs) {
            self.sides[side].stop(number, Why::GaveWay);
        }
        Ok(())
    }

    /// The places beside the front that have something of this now, and the number of the job in each.
    pub fn in_the_way(&self, needs: Needs) -> impl Iterator<Item = (usize, u32)> {
        self.sides.iter().enumerate().filter_map(move |(at, side)| Some((at, side.holds(needs)?.0)))
    }

    /// Begins a job in this place beside the front. It takes nothing from anybody.
    pub fn start_beside(&self, side: usize, job: Job<W>) -> Result<(), InUse> {
        if let Some((number, _)) = self.all().find_map(|other| other.holds(job.needs)) {
            return Err(InUse::ByJob(number));
        }
        if !self.front.is_free(job.needs) {
            return Err(InUse::ByService);
        }
        self.sides[side].start(job)
    }

    /// See [`Runner::stop`].
    pub fn stop(&self, number: u32, why: Why) -> bool {
        self.all().any(|runner| runner.stop(number, why))
    }

    /// See [`Runner::change`].
    pub fn change(&self, number: u32, work: W) -> bool {
        self.all().find(|runner| runner.front() == Some(number)).is_some_and(|runner| runner.change(number, work))
    }

    /// The number of the job in front, until its end was told.
    pub fn front(&self) -> Option<u32> {
        self.front.front()
    }

    pub fn beside(&self, side: usize) -> Option<u32> {
        self.sides[side].front()
    }

    /// See [`Runner::lend`].
    pub fn lend(&self, needs: Needs) -> Result<Loan<'_>, InUse> {
        if let Some((number, _)) = self.sides.iter().find_map(|side| side.holds(needs)) {
            return Err(InUse::ByJob(number));
        }
        self.front.lend(needs)
    }

    /// Waits for what any of the jobs tells, with its number.
    pub async fn news(&self) -> (u32, News<F>) {
        poll_fn(|cx| self.poll_news(cx)).await
    }

    /// The front is heard first, because the person looks at that.
    pub fn poll_news(&self, cx: &mut Context<'_>) -> Poll<(u32, News<F>)> {
        if let Poll::Ready(news) = self.front.poll_news(cx) {
            return Poll::Ready(news);
        }
        let news = self.sides.iter().map(|side| side.poll_news(cx)).find(Poll::is_ready).unwrap_or(Poll::Pending);
        if let Poll::Ready((_, News::Ended(_))) = news {
            // It may have been in the way of the job in front.
            self.front.look_again();
        }
        news
    }

    /// See [`Runner::next`]. One task takes the jobs in front.
    pub async fn next(&self) -> (Running<'_, W, F, FACTS>, W) {
        self.front.next_when(|needs| self.in_the_way(needs).next().is_none()).await
    }

    /// The same for this place beside the front, which has a task of its own.
    pub async fn next_beside(&self, side: usize) -> (Running<'_, W, F, FACTS>, W) {
        self.sides[side].next().await
    }
}
