// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::{Pin, pin},
    task::{Context, Poll},
};

/// Does this work in a call of its own. The worker is one task and the stack is small, but the compiler would give one
/// function the room of every kind of card at once.
pub(crate) async fn apart<F: Future>(make: impl FnOnce() -> F) -> F::Output {
    let mut work = pin!(None);
    begin(work.as_mut(), make);
    poll_fn(|cx| go_on(work.as_mut(), cx)).await
}

#[inline(never)]
fn begin<F>(mut work: Pin<&mut Option<F>>, make: impl FnOnce() -> F) {
    work.set(Some(make()));
}

#[inline(never)]
fn go_on<F: Future>(work: Pin<&mut Option<F>>, cx: &mut Context<'_>) -> Poll<F::Output> {
    work.as_pin_mut().map_or(Poll::Pending, |work| work.poll(cx))
}
