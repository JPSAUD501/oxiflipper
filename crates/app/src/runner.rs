// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::{Context, Poll};

use oxiflipper_ports::{Clock, Stop, WakerSlot};

use crate::{End, Needs, News, Tell, news::Board};

/// How long a job has to end by itself after it was told to stop, in milliseconds. A starting point: a block of a tag
/// takes a few of them, and a person who pressed Back does not wait for more.
const GRACE: u64 = 1000;

/// A job to do. `W` is the work itself, such as which button of which remote to send.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Job<W> {
    /// Its number, the same for the screen, the record and a program. The link gives it, whoever started the job.
    pub number: u32,
    pub by: By,
    pub reach: Reach,
    pub needs: Needs,
    pub work: W,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    /// With the keys.
    Person,
    /// A program that came over a link.
    Program,
}

/// What a job does to what is around it, which says how it can be stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    /// Nothing outside of the device notices.
    Reads,
    /// A code that began when the key was let go still goes out whole.
    Sends,
    /// It writes to a tag, and ends between two blocks.
    Writes,
    /// Nothing stops it, because the device or a tag would be broken after it.
    Critical,
}

/// Why a job had to stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Back,
    /// The key that it goes on for is up.
    LetGo,
    /// The person is somewhere else, or wants another one.
    Left,
    Locked,
    /// The program that started it is gone.
    LinkLost,
    /// The program that started it said so.
    Told,
    TooLong,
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
    job: Job<W>,
    state: State,
    asked: Option<Why>,
}

#[derive(Clone, Copy)]
enum State {
    Waits,
    Runs,
    /// Nobody was told yet.
    IsOver(End),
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
    /// news of another job.
    pub fn start(&self, job: Job<W>) -> Result<(), InUse> {
        let mut front = self.front.borrow_mut();
        if let Some(front) = &*front {
            return Err(InUse::ByJob(front.job.number));
        }
        if job.needs.and(self.lent.get()).is_none() {
            return Err(InUse::ByService);
        }
        *front = Some(Front { job, state: State::Waits, asked: None });
        self.worker.wake();
        Ok(())
    }

    /// The number of the job in front, until its end was told.
    pub fn front(&self) -> Option<u32> {
        self.front.borrow().as_ref().map(|front| front.job.number)
    }

    /// Tells a job to stop, and says whether it will. One that is over does not mind, so an order that comes late never
    /// stops the job after it. A job that is [`Reach::Critical`] goes on.
    pub fn stop(&self, number: u32, why: Why) -> bool {
        let mut place = self.front.borrow_mut();
        let Some(front) = place.as_mut().filter(|front| front.job.number == number) else { return false };
        match front.state {
            State::IsOver(_) => return false,
            _ if front.job.reach == Reach::Critical => return false,
            State::Waits => {
                front.state = State::IsOver(End { why: Some(why), is_whole: false });
                self.board.reader.wake();
            }
            State::Runs => {
                // The first reason is the one that is told, except that Back still hurries a job that was only told to
                // finish its code.
                if front.asked.is_none_or(|asked| front.job.is_gentle(asked)) {
                    front.asked = Some(why);
                }
                self.worker.wake();
            }
        }
        true
    }

    /// Compares what the person wants now, by where they are and which key they hold, with what goes on. It stops what is
    /// no longer wanted, and says whether to [start](Self::start) what is.
    ///
    /// Asked after every key and every piece of news, this is all that keeps a job going, so no way out of a screen can
    /// forget to stop it. What a program started is not of the person to want, and Back stops that one by its number.
    #[must_use]
    pub fn wants(&self, work: Option<&W>) -> bool
    where
        W: PartialEq,
    {
        let number = match &*self.front.borrow() {
            None => return work.is_some(),
            Some(front) if front.job.by == By::Program || work == Some(&front.job.work) => return false,
            Some(front) => front.job.number,
        };
        self.stop(number, if work.is_some() { Why::Left } else { Why::LetGo });
        false
    }

    /// Lends parts of the device to a service, for as long as no job needs them.
    pub fn lend(&self, needs: Needs) -> Result<Loan<'_>, InUse> {
        if let Some(front) = &*self.front.borrow()
            && !matches!(front.state, State::IsOver(_))
            && front.job.needs.and(needs).is_none()
        {
            return Err(InUse::ByJob(front.job.number));
        }
        self.lent.set(self.lent.get().and(needs).ok_or(InUse::ByService)?);
        Ok(Loan { lent: &self.lent, needs })
    }

    /// Waits for what the job in front tells, with its number.
    pub async fn news(&self) -> (u32, News<F>) {
        poll_fn(|cx| self.poll_news(cx)).await
    }

    pub fn poll_news(&self, cx: &mut Context<'_>) -> Poll<(u32, News<F>)> {
        let mut place = self.front.borrow_mut();
        if let Some(front) = &*place {
            let number = front.job.number;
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

    /// Waits for a job to do.
    ///
    /// The end of the job is told when this is dropped. So who works takes it first and borrows the drivers after it,
    /// because what is made last is dropped first.
    pub async fn next(&self) -> Running<'_, W, F, FACTS>
    where
        W: Clone,
    {
        let job = poll_fn(|cx| {
            if let Some(front) = &mut *self.front.borrow_mut()
                && let State::Waits = front.state
            {
                front.state = State::Runs;
                return Poll::Ready(front.job.clone());
            }
            self.worker.register(cx.waker());
            Poll::Pending
        })
        .await;
        Running { runner: self, job, stop: Stop::new(), is_whole: Cell::new(false) }
    }

    fn asked(&self) -> Option<Why> {
        self.front.borrow().as_ref().and_then(|front| front.asked)
    }
}

impl<W> Job<W> {
    /// Whether this leaves it the time to send a code whole.
    fn is_gentle(&self, why: Why) -> bool {
        self.reach == Reach::Sends && why == Why::LetGo
    }
}

/// Parts of the device that a service has, until this is dropped.
#[must_use = "it goes back at once"]
pub struct Loan<'r> {
    lent: &'r Cell<Needs>,
    needs: Needs,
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
    job: Job<W>,
    stop: Stop,
    is_whole: Cell<bool>,
}

impl<W, F, const FACTS: usize> Running<'_, W, F, FACTS> {
    pub const fn job(&self) -> &Job<W> {
        &self.job
    }

    /// What tells the job to stop, for the job and for the ports that send.
    pub const fn stop(&self) -> &Stop {
        &self.stop
    }

    /// Where the job tells what it finds out.
    pub fn tell<T: Into<F>>(&self) -> Tell<'_, T> {
        Tell::new(&self.runner.board)
    }

    /// Does the work until it ends. When it was told to stop and does not, it is dropped after a moment, and this gives
    /// `None`. As [`Stop::race`], it takes what makes the future.
    pub async fn run<J: Future>(&self, clock: &dyn Clock, work: impl FnOnce() -> J) -> Option<J::Output> {
        let mut work = pin!(work());
        let mut end = None;
        poll_fn(|cx| {
            // The job looks at its stop only in here, so it never sees an old one.
            match self.runner.asked() {
                Some(why) if self.job.is_gentle(why) => self.stop.let_go(),
                Some(_) => {
                    self.stop.stop();
                    end.get_or_insert_with(|| clock.now().saturating_add(GRACE));
                }
                None => {}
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

impl<W, F, const FACTS: usize> Drop for Running<'_, W, F, FACTS> {
    fn drop(&mut self) {
        if let Some(front) = &mut *self.runner.front.borrow_mut() {
            front.state = State::IsOver(End { why: front.asked, is_whole: self.is_whole.get() });
        }
        self.runner.board.reader.wake();
    }
}
