// SPDX-License-Identifier: GPL-3.0-only

use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};

use crate::Clock;

/// Runs tasks side by side, as the device does. A task is only polled when something woke it, so a driver that forgets
/// to wake somebody leaves it asleep here too.
#[derive(Default)]
pub struct Tasks<'a> {
    tasks: Vec<Task<'a>>,
    turn: usize,
}

struct Task<'a> {
    /// None once it is over.
    future: Option<Pin<Box<dyn Future<Output = ()> + 'a>>>,
    alarm: Arc<Alarm>,
}

struct Alarm(AtomicBool);

impl Wake for Alarm {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl<'a> Tasks<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a task, and gives its number.
    pub fn add<T>(&mut self, future: impl Future<Output = T> + 'a) -> usize {
        let future = Box::pin(async {
            future.await;
        });
        self.tasks.push(Task { future: Some(future), alarm: Arc::new(Alarm(AtomicBool::new(true))) });
        self.tasks.len() - 1
    }

    /// Whether a task ended, or was dropped.
    pub fn is_over(&self, task: usize) -> bool {
        self.tasks.get(task).is_none_or(|task| task.future.is_none())
    }

    /// Drops a task where it is.
    pub fn drop(&mut self, task: usize) {
        if let Some(task) = self.tasks.get_mut(task) {
            task.future = None;
        }
    }

    /// Polls the next task that is awake, once. It says no when all of them sleep.
    pub fn step(&mut self) -> bool {
        for _ in 0..self.tasks.len() {
            let at = self.turn % self.tasks.len();
            self.turn = at + 1;
            let task = &mut self.tasks[at];
            let Some(future) = &mut task.future else { continue };
            if !task.alarm.0.swap(false, Ordering::Relaxed) {
                continue;
            }
            let waker = Waker::from(task.alarm.clone());
            if future.as_mut().poll(&mut Context::from_waker(&waker)).is_ready() {
                task.future = None;
            }
            return true;
        }
        false
    }

    /// Goes on until all of them sleep. The clock stands still.
    ///
    /// # Panics
    ///
    /// When there is no end to it, because a task goes on without waiting for anything.
    pub fn settle(&mut self) {
        const MANY: usize = 10_000_000;
        assert!((0..MANY).any(|_| !self.step()), "a task never sleeps");
    }

    /// Does this to its end, at once, while the others go on with what it asks of them. The clock stands still.
    ///
    /// # Panics
    ///
    /// When it waits for something that none of them brings.
    pub fn finish<T>(&mut self, work: impl Future<Output = T>) -> T {
        let alarm = Arc::new(Alarm(AtomicBool::new(false)));
        let waker = Waker::from(alarm.clone());
        let mut work = pin!(work);
        loop {
            if let Poll::Ready(value) = work.as_mut().poll(&mut Context::from_waker(&waker)) {
                return value;
            }
            let is_awake = alarm.0.swap(false, Ordering::Relaxed);
            assert!(self.step() || is_awake, "it waits for something that never comes");
        }
    }

    /// Goes on for as many milliseconds. The clock jumps from one moment that somebody waits for to the next.
    pub fn run_for(&mut self, clock: &Clock, milliseconds: u64) {
        let end = clock.time() + milliseconds;
        self.settle();
        while let Some(next) = clock.next().filter(|next| *next <= end) {
            clock.set_time(next);
            self.settle();
        }
        clock.set_time(end);
        self.settle();
    }
}

/// Waits for a future that needs nobody else, such as a call to a card that has no other user.
///
/// # Panics
///
/// When it does need somebody.
pub fn run<T>(future: impl Future<Output = T>) -> T {
    let alarm = Arc::new(Alarm(AtomicBool::new(true)));
    let waker = Waker::from(alarm.clone());
    let mut future = pin!(future);
    while alarm.0.swap(false, Ordering::Relaxed) {
        if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(&waker)) {
            return value;
        }
    }
    panic!("it waits for something that never comes")
}

/// Waits for one turn, where the hardware would take its time. It is also a place where a task can be dropped.
#[derive(Default)]
pub struct Pause(bool);

impl Future for Pause {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) {
            return Poll::Ready(());
        }
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}
