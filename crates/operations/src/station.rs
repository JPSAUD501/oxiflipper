// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::convert::Infallible;
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::{Context, Poll, Waker};

use embassy_futures::select::{Either3, select3};
use oxiflipper_app::{Job, Needs, News, Progress, Runner, Running, Tell, Why};
use oxiflipper_console::Effect;
use oxiflipper_ports::{Clock, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, Permit};

use crate::{
    Calls, Settings, Takes, Turns,
    taking::{Jobs, Taking},
};

/// How many things that a job found wait for the command.
const FACTS: usize = 6;

/// What a job does, for commands.
pub(crate) trait Does {
    fn effect(&self) -> Effect;
}

macro_rules! areas {
    ($($work:ty)*) => {$(
        impl Does for $work {
            fn effect(&self) -> Effect {
                oxiflipper_ui::Work::effect(self)
            }
        }
    )*};
}

areas! {
    oxiflipper_area_ibutton::Work
    oxiflipper_area_infrared::Work
    oxiflipper_area_pins::Work
    oxiflipper_area_rfid::Work
}

/// A work, and what lets it do more than listen.
struct Order<W> {
    work: W,
    permit: Option<Permit>,
}

/// What a job tells.
pub(crate) enum Fact<F> {
    Found(F),
    /// The last one of each job that nobody stopped.
    Over(Ending),
}

impl<F> From<F> for Fact<F> {
    fn from(found: F) -> Self {
        Self::Found(found)
    }
}

/// What a command hears of its job.
#[allow(clippy::large_enum_variant, reason = "it is looked at at once, and there is no heap for it")]
pub(crate) enum Came<F> {
    Fact(F),
    Progress(Progress),
    Over(Ending),
}

/// Where a command, which says what is to be done, and whoever has the drivers meet. Both are in the same file, and this
/// is there for as long as they are. `W` are the works of their area, and `F` is what those find.
pub(crate) struct Station<'t, W, F> {
    pub turns: &'t Turns,
    jobs: Runner<Order<W>, Fact<F>, FACTS>,
    /// Of the last job.
    number: Cell<u32>,
    /// Whether that one is not over yet.
    goes_on: Cell<bool>,
    /// How it ended, until that is told.
    ending: Cell<Option<Ending>>,
    /// Why a job failed where the command has no word for it.
    failure: Cell<Option<ProblemCode>>,
}

impl<'t, W: Does, F> Station<'t, W, F> {
    pub fn new(turns: &'t Turns) -> Self {
        Self {
            turns,
            jobs: Runner::new(),
            number: Cell::new(0),
            goes_on: Cell::new(false),
            ending: Cell::new(None),
            failure: Cell::new(None),
        }
    }

    pub fn settings(&self) -> Settings {
        self.turns.settings()
    }

    /// Hands a work to whoever works. The one before it has to be over.
    pub fn start(&self, work: W) {
        let effect = work.effect();
        self.start_as(work, effect);
    }

    /// The same, for a work that does more here than its area says.
    pub fn start_as(&self, work: W, effect: Effect) {
        let permit = if effect > Effect::Listens { self.turns.permit.take() } else { None };
        let number = self.number.get().wrapping_add(1);
        if self.jobs.start(Job { number, effect, needs: Needs::NOTHING, work: Order { work, permit } }).is_ok() {
            self.number.set(number);
            self.goes_on.set(true);
            self.ending.set(None);
        } else {
            debug_assert!(false, "two jobs at once");
        }
    }

    pub fn goes_on(&self) -> bool {
        self.goes_on.get()
    }

    /// Tells the job to stop. [`Station::finish`] waits for that.
    pub fn stop(&self) {
        self.jobs.stop(self.number.get(), Why::Person);
    }

    /// How the job ends. What else it tells is let go of.
    pub async fn over(&self) -> Ending {
        loop {
            if let Came::Over(ending) = self.news().await {
                return ending;
            }
        }
    }

    /// Stops the job, and waits until all that it had is free. It can be dropped, and then it is called again.
    pub async fn finish(&self) {
        self.stop();
        while self.goes_on() {
            self.news().await;
        }
    }

    fn poll_news(&self, cx: &mut Context<'_>) -> Poll<Came<F>> {
        loop {
            if !self.goes_on() {
                return Poll::Ready(Came::Over(Ending::Done));
            }
            return match self.jobs.poll_news(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready((_, News::Fact(Fact::Over(ending)))) => {
                    self.ending.set(Some(ending));
                    continue;
                }
                Poll::Ready((_, News::Fact(Fact::Found(found)))) => Poll::Ready(Came::Fact(found)),
                Poll::Ready((_, News::Progress(progress))) => Poll::Ready(Came::Progress(progress)),
                Poll::Ready((_, News::Ended(_))) => {
                    self.goes_on.set(false);
                    Poll::Ready(Came::Over(self.ending.take().unwrap_or(Ending::Stopped)))
                }
            };
        }
    }

    pub async fn news(&self) -> Came<F> {
        poll_fn(|cx| self.poll_news(cx)).await
    }

    /// What came until now, for a command that looks again soon. Without a job there is nothing.
    pub fn look(&self) -> Option<Came<F>> {
        if !self.goes_on() {
            return None;
        }
        match self.poll_news(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(came) => Some(came),
            Poll::Pending => None,
        }
    }

    /// The command has no word for why its job ended, so it is said after what it says.
    pub fn failed(&self, ending: Ending) {
        if let Ending::Failed(code) = ending {
            self.failure.set(Some(code));
        }
    }

    /// Answers with these commands, and does their jobs one after the other, for as long as this is there.
    pub async fn serve<C: Takes>(&self, calls: &Calls, commands: C, mut does: impl AsyncFnMut(&Doing<'_, W, F>)) -> ! {
        let mut commands = Taking::new(self, commands);
        let work = async {
            loop {
                let (running, Order { work, permit }) = self.jobs.next().await;
                does(&Doing { turns: self.turns, work, running, permit }).await;
            }
        };
        // Back stops the job at once, whatever the command line does meanwhile.
        let mut watch = pin!(poll_fn(|cx| {
            if self.turns.poll_stopped(cx).is_ready() {
                self.stop();
            }
            Poll::<Infallible>::Pending
        }));
        let both = poll_fn(|cx| watch.as_mut().poll(cx));
        match select3(both, calls.meeting.serve(&mut commands), work).await {
            Either3::First(never) => match never {},
            Either3::Second(never) | Either3::Third(never) => never,
        }
    }
}

impl<W: Does, F> Jobs for Station<'_, W, F> {
    fn take_failure(&self) -> Option<ProblemCode> {
        self.failure.take()
    }

    async fn finish(&self) {
        Station::finish(self).await;
    }

    fn pass_over(&self) {
        while let Some(came) = self.look() {
            if let Came::Over(ending) = came {
                self.failed(ending);
            }
        }
    }
}

/// A work that began. When it is dropped it is over, and until then it needs the drivers.
pub(crate) struct Doing<'s, W, F> {
    turns: &'s Turns,
    pub work: W,
    running: Running<'s, Order<W>, Fact<F>, FACTS>,
    permit: Option<Permit>,
}

impl<W, F> Drop for Doing<'_, W, F> {
    /// The person said yes to the command, which may need more than one job. Whoever ends it hears that this one is over
    /// only after this, so no yes is left behind.
    fn drop(&mut self) {
        if let Some(permit) = self.permit.take() {
            self.turns.permit.set(Some(permit));
        }
    }
}

impl<W, F> Doing<'_, W, F> {
    pub fn stop(&self) -> &Stop {
        self.running.stop()
    }

    /// There is none for what only reads or listens. Without it no port that sends or writes is lent.
    pub fn permit(&self) -> Option<&Permit> {
        self.permit.as_ref()
    }

    pub fn tell<T>(&self) -> Tell<'_, T>
    where
        Fact<F>: From<T>,
    {
        self.running.tell()
    }

    /// Does a piece of it, or gives none when the job was told to stop. What is done beside this is never stopped.
    pub async fn unless_stopped<J: Future>(&self, clock: &dyn Clock, piece: impl FnOnce() -> J) -> Option<J::Output> {
        self.running.run(clock, || self.stop().race(piece)).await?.ok()
    }

    /// Does it to its end, and tells how that was.
    pub async fn go<J: Future<Output = Ending>>(&self, clock: &dyn Clock, job: impl FnOnce() -> J) {
        let ending = self.running.run(clock, job).await.unwrap_or(Ending::Stopped);
        // When it was told to stop nobody may look at what is left, but the end of the job is told in any case.
        if ending != Ending::Stopped {
            self.running.run(clock, async || self.running.tell().fact(Fact::<F>::Over(ending)).await).await;
        }
    }
}
