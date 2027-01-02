//! The places where a card lets its caller wait, and where that one can go away.
//!
//! A call of the storage comes back when it is done, so what it waited is made up for after it: whoever asked is only told
//! after as many polls as it had pauses. A call that has more of them than there are polls left ends at the last one, with
//! [`Fault::Stopped`], and is dropped there.

use std::{
    cell::Cell,
    future::{Future, pending},
    pin::{Pin, pin},
    task::{Context, Poll, Waker},
};

use oxiflipper_storage::Fault;

thread_local! {
    static LEFT: Cell<usize> = const { Cell::new(usize::MAX) };
    static PAUSES: Cell<usize> = const { Cell::new(0) };
}

pub fn pause() -> Result<(), Fault> {
    let pauses = PAUSES.get() + 1;
    PAUSES.set(pauses);
    if pauses < LEFT.get() { Ok(()) } else { Err(Fault::Stopped) }
}

/// What [`Blocks::run`](oxiflipper_storage::Blocks::run) is for a card with these pauses.
pub async fn work<T>(work: impl FnOnce() -> T) -> T {
    PAUSES.set(0);
    let value = work();
    let pauses = PAUSES.get();
    if pauses >= LEFT.get() {
        return pending().await;
    }
    for _ in 0..pauses {
        Pause(false).await;
    }
    value
}

struct Pause(bool);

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

/// Polls something that is dropped after `left` polls, with this one.
pub fn poll<F: Future>(left: usize, future: Pin<&mut F>) -> Poll<F::Output> {
    LEFT.set(left);
    let polled = future.poll(&mut Context::from_waker(Waker::noop()));
    LEFT.set(usize::MAX);
    polled
}

/// Drops a future after so many polls. `None` when it was not done by then.
pub fn run_for<T>(polls: usize, future: impl Future<Output = T>) -> Option<T> {
    let mut future = pin!(future);
    for left in (1..=polls).rev() {
        if let Poll::Ready(value) = poll(left, future.as_mut()) {
            return Some(value);
        }
    }
    None
}

pub fn run<T>(future: impl Future<Output = T>) -> T {
    run_for(usize::MAX, future).expect("it ends")
}
