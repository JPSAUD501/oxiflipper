// SPDX-License-Identifier: GPL-3.0-only

use core::array;
use core::cell::{Cell, RefCell};
use core::future::poll_fn;
use core::pin::Pin;
use core::task::{Context, Poll, ready};

use oxiflipper_ports::WakerSlot;

use crate::Why;

/// What is told of a job. `F` is what the jobs find out, such as a signal that was heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum News<F> {
    /// None of these is lost, and they come in order.
    Fact(F),
    /// Only the latest is told, and before the facts that came after it.
    Progress(Progress),
    /// It comes last, and everything that the job had is free again.
    Ended(End),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Progress {
    pub done: u32,
    /// Zero when nobody knows.
    pub total: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct End {
    /// None when it ended by itself.
    pub why: Option<Why>,
    /// Whether it came to an end of its own, also one after it was asked to stop. If not, it was dropped where it was, or
    /// never began.
    pub is_whole: bool,
}

/// Where the news of the job in front waits until somebody looks.
pub(crate) struct Board<F, const FACTS: usize> {
    facts: RefCell<Facts<F, FACTS>>,
    progress: Cell<Option<Latest>>,
    /// The job, when there is no room for another fact.
    room: WakerSlot,
    pub(crate) reader: WakerSlot,
}

#[derive(Clone, Copy)]
struct Latest {
    progress: Progress,
    /// How many of the facts that wait were told before it.
    behind: usize,
}

struct Facts<F, const FACTS: usize> {
    kept: [Option<F>; FACTS],
    first: usize,
}

impl<F, const FACTS: usize> Board<F, FACTS> {
    pub fn new() -> Self {
        Self {
            facts: RefCell::new(Facts::new()),
            progress: Cell::new(None),
            room: WakerSlot::new(),
            reader: WakerSlot::new(),
        }
    }

    pub fn take(&self) -> Option<News<F>> {
        let latest = self.progress.take();
        if let Some(Latest { progress, behind: 0 }) = latest {
            return Some(News::Progress(progress));
        }
        self.progress.set(latest.map(|latest| Latest { behind: latest.behind - 1, ..latest }));
        let fact = self.facts.borrow_mut().take()?;
        self.room.wake();
        Some(News::Fact(fact))
    }
}

impl<F, const FACTS: usize> Facts<F, FACTS> {
    fn new() -> Self {
        const { assert!(FACTS > 0, "a job could not tell anything") };
        Self { kept: array::from_fn(|_| None), first: 0 }
    }

    fn take(&mut self) -> Option<F> {
        let fact = self.kept[self.first].take()?;
        self.first = (self.first + 1) % FACTS;
        Some(fact)
    }

    fn count(&self) -> usize {
        self.kept.iter().flatten().count()
    }

    /// Where the next one goes, if there is room.
    fn room(&mut self) -> Option<&mut Option<F>> {
        let place = (self.first..).take(FACTS).map(|at| at % FACTS).find(|at| self.kept[*at].is_none())?;
        Some(&mut self.kept[place])
    }
}

/// How a job tells what it does. `F` is what the jobs of its area find out.
pub struct Tell<'r, F> {
    board: &'r dyn Hears<F>,
}

/// Where a job tells it. A platform that keeps what was found somewhere else has its own in front of the runner's.
pub trait Hears<F> {
    /// It takes the fact once there is room for it, and wakes whoever asked as soon as there may be. Without one it only
    /// says whether there is room.
    fn poll_fact(&self, cx: &mut Context<'_>, fact: &mut Option<F>) -> Poll<()>;
    fn progress(&self, progress: Progress);
}

impl<A, F: Into<A>, const FACTS: usize> Hears<F> for Board<A, FACTS> {
    fn poll_fact(&self, cx: &mut Context<'_>, fact: &mut Option<F>) -> Poll<()> {
        let mut facts = self.facts.borrow_mut();
        let Some(room) = facts.room() else {
            self.room.register(cx.waker());
            return Poll::Pending;
        };
        if let Some(fact) = fact.take() {
            *room = Some(fact.into());
            self.reader.wake();
        }
        Poll::Ready(())
    }

    fn progress(&self, progress: Progress) {
        self.progress.set(Some(Latest { progress, behind: self.facts.borrow().count() }));
        self.reader.wake();
    }
}

impl<'r, F> Tell<'r, F> {
    pub fn new(board: &'r dyn Hears<F>) -> Self {
        Self { board }
    }

    /// Tells something that must not be lost. It waits while nobody looks at the ones before.
    ///
    /// It is no `async fn`, because one keeps what it was given beside what it made of it, and a fact is large.
    pub fn fact(&self, fact: F) -> impl Future<Output = ()> {
        let mut fact = Some(fact);
        poll_fn(move |cx| self.poll_fact(cx, &mut fact))
    }

    /// See [`Hears::poll_fact`].
    pub fn poll_fact(&self, cx: &mut Context<'_>, fact: &mut Option<F>) -> Poll<()> {
        self.board.poll_fact(cx, fact)
    }

    /// Tells how far it is. `total` is zero when nobody knows.
    pub fn progress(&self, done: u32, total: u32) {
        self.board.progress(Progress { done, total });
    }
}

/// For a work that has no way to wait where it finds something, such as in the middle of a list. There is room for `FACTS`
/// things, and that has to be the most that it finds before it waits for anything.
pub struct Outbox<F, const FACTS: usize>(RefCell<Facts<F, FACTS>>);

impl<F, const FACTS: usize> Default for Outbox<F, FACTS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F, const FACTS: usize> Outbox<F, FACTS> {
    pub fn new() -> Self {
        Self(RefCell::new(Facts::new()))
    }

    pub fn put(&self, fact: F) {
        let mut facts = self.0.borrow_mut();
        let room = facts.room();
        debug_assert!(room.is_some(), "a work found more than {FACTS} things at once");
        if let Some(room) = room {
            *room = Some(fact);
        }
    }

    /// Does the work, and tells all that it puts in here. The work goes on once somebody had room for the last of it.
    /// Whoever asks has the work in its place, because a future that is handed over has its room twice.
    pub async fn empty_into<O>(&self, tell: &Tell<'_, F>, mut work: Pin<&mut dyn Future<Output = O>>) -> O {
        let (mut fact, mut done) = (None, None);
        poll_fn(|cx| {
            loop {
                if fact.is_none() {
                    fact = self.0.borrow_mut().take();
                }
                if fact.is_some() {
                    ready!(tell.board.poll_fact(cx, &mut fact));
                } else if let Some(done) = done.take() {
                    return Poll::Ready(done);
                } else {
                    match work.as_mut().poll(cx) {
                        Poll::Ready(output) => done = Some(output),
                        Poll::Pending => {
                            fact = self.0.borrow_mut().take();
                            if fact.is_none() {
                                return Poll::Pending;
                            }
                        }
                    }
                }
            }
        })
        .await
    }
}
