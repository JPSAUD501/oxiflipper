// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::{Pin, pin},
    task::{Context, Poll},
};

/// Does this work in calls of its own. All of it goes on in one task, whose stack is small. The compiler would put the work
/// into whoever waits for it, and then the stack has the room of all kinds of work at once, and once more what each keeps.
pub async fn apart<F: Future>(make: impl FnOnce() -> F) -> F::Output {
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
    match work.as_pin_mut() {
        Some(work) => work.poll(cx),
        None => Poll::Pending,
    }
}
