// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use corosensei::{Coroutine, CoroutineResult, Yielder};
use oxiflipper_ports::{Ask, Card, Here, Missed, Stand, Stop, Stopped, ask};
use oxiflipper_storage::File;

/// What goes on with the work: who is to be woken, or nobody when it is dropped.
type Next = Option<Waker>;

/// Plain code as a task, on a stack of its own, as the device has one for it.
///
/// ```
/// use oxiflipper_ports::{Clock, Stand, Stop};
/// use oxiflipper_pretend::{Device, Tasks, standing};
///
/// let device = Device::new();
/// let clock = device.clock.clone();
/// let mut tasks = Tasks::new();
/// let nap = tasks.add(standing(move |here| {
///     let stop = Stop::new();
///     Stand::new(here, &stop).wait((&clock as &dyn Clock).sleep(500))
/// }));
/// tasks.run_for(&device.clock, 499);
/// assert!(!tasks.is_over(nap));
/// tasks.run_for(&device.clock, 1);
/// assert!(tasks.is_over(nap));
/// ```
pub fn standing<T: 'static>(work: impl FnOnce(&dyn Here) -> T + 'static) -> Standing<T> {
    Standing(Coroutine::new(|yielder: &Yielder<Next, ()>, next| work(&Place { yielder, next: RefCell::new(next) })))
}

pub struct Standing<T>(Coroutine<Next, (), T>);

struct Place<'y> {
    yielder: &'y Yielder<Next, ()>,
    next: RefCell<Next>,
}

impl Here for Place<'_> {
    fn stand(&self, poll: &mut dyn FnMut(&mut Context<'_>) -> Poll<()>) -> Result<(), Stopped> {
        loop {
            let waker = self.next.borrow().clone().ok_or(Stopped)?;
            if poll(&mut Context::from_waker(&waker)).is_ready() {
                return Ok(());
            }
            let next = self.yielder.suspend(());
            self.next.replace(next);
        }
    }

    fn ask(&self, stop: &Stop, card: &dyn Card, asked: &mut Ask<'_>, opened: Option<&mut File>) -> Result<(), Missed> {
        ask(Stand::new(self, stop), card, asked, opened)
    }
}

impl<T> Future for Standing<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        match self.0.resume(Some(cx.waker().clone())) {
            CoroutineResult::Yield(()) => Poll::Pending,
            CoroutineResult::Return(value) => Poll::Ready(value),
        }
    }
}

impl<T> Drop for Standing<T> {
    /// Lets the work come to its end.
    fn drop(&mut self) {
        while self.0.started() && !self.0.done() {
            self.0.resume(None);
        }
    }
}
