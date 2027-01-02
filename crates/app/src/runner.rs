// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::mem;
use core::pin::pin;
use core::task::{Context, Poll};

use oxiflipper_ports::{Clock, Stop, WakerSlot};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};

use crate::{End, Needs, News, Tell, news::Board};

/// How long a job has to end by itself after it was told to stop, in milliseconds. A starting point: a block of a tag
/// takes a few of them, and a person who pressed Back does not wait for more.
const GRACE: u64 = 1000;

/// A job to do. `W` is all that whoever does it needs: the work, such as which button of which remote to send, and the
/// permit of one that sends. It moves to who works, so a permit that cannot be copied stays the only one.
#[derive(Debug)]
pub struct Job<W> {
    /// Its number, the same for the screen, the record and a program. The link gives it, whoever started the job.
    pub number: u32,
    /// The strongest thing that it does, which says how it can be stopped. What [sends](Effect::Sends) ends its code when
    /// the key is let go, and nothing stops what is [critical](Effect::Critical).
    pub effect: Effect,
    pub needs: Needs,
    pub work: W,
}

/// Why a job had to stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// The key that it goes on for is up. What sends still sends its code, also when it did not begin yet.
    LetGo,
    /// The person pressed Back, locked the device or went somewhere else.
    Person,
    /// The link said so, and why.
    Link(ProblemCode),
    /// It went on beside, and the job that comes to the front needs what it has. Nobody stopped it, so it begins again when
    /// that is free.
    GaveWay,
}

/// Why something cannot be had now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InUse {
    /// By the job with this number.
    ByJob(u32),
    /// By a service, such as the one for the expansion modules.
    ByService,
}

/// Has the job that is in front, between who decides and who works.
///
/// `F` is what jobs find out, and up to `FACTS` of these wait for somebody to look.
pub struct Runner<W, F, const FACTS: usize> {
    front: RefCell<Option<Front<W>>>,
    /// What the services have.
    lent: Cell<Needs>,
    board: Board<F, FACTS>,
    worker: WakerSlot,
}

struct Front<W> {
    number: u32,
    effect: Effect,
    needs: Needs,
    state: State,
    asked: Option<Why>,
    /// What is to be done, until it begins, and then what it is to go on with, until it looks.
    work: Option<W>,
}

#[derive(Clone, Copy)]
enum State {
    Waits,
    Runs,
    /// Nobody was told yet.
    IsOver(End),
}

impl<W> Front<W> {
    /// Whether this leaves it the time to send a code whole.
    fn is_gentle(&self, why: Why) -> bool {
        self.effect == Effect::Sends && why == Why::LetGo
    }
}

impl<W, F, const FACTS: usize> Default for Runner<W, F, FACTS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<W, F, const FACTS: usize> Runner<W, F, FACTS> {
    pub fn new() -> Self {
        Self {
            front: RefCell::new(None),
            lent: Cell::new(Needs::NOTHING),
            board: Board::new(),
            worker: WakerSlot::new(),
        }
    }

    /// Puts a job in front. The one before has to be over, and its [`News::Ended`] taken, so that no screen gets the
    /// news of another job. It is done once, and only somebody who asks for it again starts it again.
    pub fn start(&self, job: Job<W>) -> Result<(), InUse> {
        let mut front = self.front.borrow_mut();
        if let Some(front) = &*front {
            return Err(InUse::ByJob(front.number));
        }
        let Job { number, effect, needs, work } = job;
        if !self.is_free(needs) {
            return Err(InUse::ByService);
        }
        *front = Some(Front { number, effect, needs, state: State::Waits, asked: None, work: Some(work) });
        self.worker.wake();
        Ok(())
    }

    /// The number and the effect of the job that has something of this now.
    pub(crate) fn holds(&self, needs: Needs) -> Option<(u32, Effect)> {
        let front = self.front.borrow();
        let has_it = |front: &&Front<W>| !matches!(front.state, State::IsOver(_)) && front.needs.and(needs).is_none();
        front.as_ref().filter(has_it).map(|front| (front.number, front.effect))
    }

    /// Gives a job another value of its work, such as another speed or an answer that it waits for. Only the latest one
    /// counts. It says whether there is somebody who takes it: one that did not begin yet begins with this one, and one that
    /// is over or was told to stop does not mind. The needs and the effect stay, so a work that needs more is another job.
    pub fn change(&self, number: u32, work: W) -> bool {
        let mut place = self.front.borrow_mut();
        let going = place.as_mut().filter(|front| front.number == number && front.asked.is_none());
        let Some(front) = going else { return false };
        if let State::IsOver(_) = front.state {
            return false;
        }
        front.work = Some(work);
        self.worker.wake();
        true
    }

    /// The number of the job in front, until its end was told.
    pub fn front(&self) -> Option<u32> {
        self.front.borrow().as_ref().map(|front| front.number)
    }

    /// Tells a job to stop, and says whether it will. One that is over does not mind, so an order that comes late never
    /// stops the job after it. A job that is [`Effect::Critical`] goes on.
    pub fn stop(&self, number: u32, why: Why) -> bool {
        let mut place = self.front.borrow_mut();
        let Some(front) = place.as_mut().filter(|front| front.number == number) else { return false };
        let is_gentle = front.is_gentle(why);
        match front.state {
            State::IsOver(_) => return false,
            _ if front.effect == Effect::Critical => return false,
            State::Waits if !is_gentle => {
                (front.state, front.work) = (State::IsOver(End { why: Some(why), is_whole: false }), None);
                self.board.reader.wake();
            }
            State::Waits | State::Runs => {
                // The first reason is the one that is told, except that Back still hurries a job that was only told to
                // finish its code.
                if front.asked.is_none_or(|asked| front.is_gentle(asked)) {
                    front.asked = Some(why);
                }
                self.worker.wake();
            }
        }
        true
    }

    /// Lends parts of the device to a service, for as long as no job needs them.
    pub fn lend(&self, needs: Needs) -> Result<Loan<'_>, InUse> {
        if let Some(front) = &*self.front.borrow()
            && !matches!(front.state, State::IsOver(_))
            && front.needs.and(needs).is_none()
        {
            return Err(InUse::ByJob(front.number));
        }
        self.lent.set(self.lent.get().and(needs).ok_or(InUse::ByService)?);
        Ok(Loan { lent: &self.lent, needs })
    }

    /// Whether no service has any of this.
    pub(crate) fn is_free(&self, needs: Needs) -> bool {
        needs.and(self.lent.get()).is_some()
    }

    /// Waits for what the job in front tells, with its number.
    pub async fn news(&self) -> (u32, News<F>) {
        poll_fn(|cx| self.poll_news(cx)).await
    }

    pub fn poll_news(&self, cx: &mut Context<'_>) -> Poll<(u32, News<F>)> {
        let mut place = self.front.borrow_mut();
        if let Some(front) = &*place {
            let number = front.number;
            if let Some(news) = self.board.take() {
                return Poll::Ready((number, news));
            }
            if let State::IsOver(end) = front.state {
                *place = None;
                return Poll::Ready((number, News::Ended(end)));
            }
        }
        self.board.reader.register(cx.waker());
        Poll::Pending
    }

    /// Waits for a job to do, and gives its work.
    ///
    /// The end of the job is told when the [`Running`] is dropped. So who works borrows the drivers after it took this,
    /// because what is made last is dropped first.
    pub async fn next(&self) -> (Running<'_, W, F, FACTS>, W) {
        self.next_when(|_| true).await
    }

    /// The same for a job that begins only when what it needs is there. Whoever makes that true lets it
    /// [look again](Self::look_again).
    pub(crate) async fn next_when(&self, is_there: impl Fn(Needs) -> bool) -> (Running<'_, W, F, FACTS>, W) {
        let work = poll_fn(|cx| {
            if let Some(front) = &mut *self.front.borrow_mut()
                && is_there(front.needs)
                && let State::Waits = front.state
                && let Some(work) = front.work.take()
            {
                front.state = State::Runs;
                return Poll::Ready(work);
            }
            self.worker.register(cx.waker());
            Poll::Pending
        })
        .await;
        (Running { runner: self, stop: Stop::new(), is_whole: Cell::new(false) }, work)
    }

    pub(crate) fn look_again(&self) {
        self.worker.wake();
    }
}

/// Parts of the device that a service has, until this is dropped.
#[must_use = "it goes back at once"]
pub struct Loan<'r> {
    lent: &'r Cell<Needs>,
    needs: Needs,
}

impl Loan<'_> {
    /// Has what another one of the same runner has too, and is the only one of the two from here on.
    pub fn join(&mut self, other: Self) {
        self.needs = self.needs.or(other.needs);
        mem::forget(other);
    }

    /// Gives this back, and has the rest.
    pub fn give_back(&mut self, needs: Needs) {
        let rest = self.needs.without(needs);
        self.lent.set(self.lent.get().without(self.needs).or(rest));
        self.needs = rest;
    }
}

impl Drop for Loan<'_> {
    fn drop(&mut self) {
        self.lent.set(self.lent.get().without(self.needs));
    }
}

/// The job that is being done. When it is dropped, the job is over.
#[must_use = "the job is over at once"]
pub struct Running<'r, W, F, const FACTS: usize> {
    runner: &'r Runner<W, F, FACTS>,
    stop: Stop,
    is_whole: Cell<bool>,
}

impl<W, F, const FACTS: usize> Running<'_, W, F, FACTS> {
    /// What tells the job to stop, for the job and for the ports that send.
    pub const fn stop(&self) -> &Stop {
        &self.stop
    }

    /// What the job has.
    pub fn needs(&self) -> Needs {
        self.runner.front.borrow().as_ref().map_or(Needs::NOTHING, |front| front.needs)
    }

    /// Where the job tells what it finds out.
    pub fn tell<T: Into<F>>(&self) -> Tell<'_, T> {
        Tell::new(&self.runner.board)
    }

    /// Where the job hears what it is to go on with.
    pub const fn changes(&self) -> Changes<'_, W> {
        Changes { front: &self.runner.front }
    }

    /// Does the work until it ends. When it was told to stop and does not, it is dropped after a moment, and this gives
    /// `None`. As [`Stop::race`], it takes what makes the future.
    pub async fn run<J: Future>(&self, clock: &dyn Clock, work: impl FnOnce() -> J) -> Option<J::Output> {
        let mut work = pin!(work());
        let mut end = None;
        poll_fn(|cx| {
            // The job looks at its stop only in here, so it never sees an old one.
            if let Some(front) = &*self.runner.front.borrow()
                && let Some(why) = front.asked
            {
                if front.is_gentle(why) {
                    self.stop.let_go();
                } else {
                    self.stop.stop();
                    end.get_or_insert_with(|| clock.now().saturating_add(GRACE));
                }
            }
            self.runner.worker.register(cx.waker());
            if let Poll::Ready(value) = work.as_mut().poll(cx) {
                self.is_whole.set(true);
                return Poll::Ready(Some(value));
            }
            match end {
                Some(end) => clock.poll_until(cx, end).map(|()| None),
                None => Poll::Pending,
            }
        })
        .await
    }
}

/// The other values of a work that goes on: see [`Runner::change`]. It is for inside of [`Running::run`], which looks after
/// each one.
#[derive(Clone, Copy)]
pub struct Changes<'r, W> {
    front: &'r RefCell<Option<Front<W>>>,
}

impl<W> Changes<'_, W> {
    /// The latest, if there is one that the job did not take yet.
    pub fn take(&self) -> Option<W> {
        self.front.borrow_mut().as_mut()?.work.take()
    }

    /// Waits for the next one.
    pub async fn next(&self) -> W {
        // `Running::run` has the waker, because all of the job is one future in there.
        poll_fn(|_| self.take().map_or(Poll::Pending, Poll::Ready)).await
    }
}

impl<W, F, const FACTS: usize> Drop for Running<'_, W, F, FACTS> {
    fn drop(&mut self) {
        if let Some(front) = &mut *self.runner.front.borrow_mut() {
            front.state = State::IsOver(End { why: front.asked, is_whole: self.is_whole.get() });
            front.work = None;
        }
        self.runner.board.reader.wake();
    }
}
