// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::{Pin, pin},
    task::{Context, Poll},
};

/// Begins a step of a long job, and waits for it, in calls of its own. The compiler likes to make one function of all that
/// waits for each other. That has the room of every step on the stack, also of those that are over or did not begin, and
/// the state of a step once more, from before it is in its place.
pub async fn apart<F: Future>(step: impl FnOnce() -> F) -> F::Output {
    #[inline(never)]
    fn go_on<F: Future>(step: Pin<&mut F>, cx: &mut Context<'_>) -> Poll<F::Output> {
        step.poll(cx)
    }
    let mut place = pin!(None);
    let mut step = begin(place.as_mut(), step);
    poll_fn(|cx| go_on(step.as_mut(), cx)).await
}

/// Makes what is waited for in its place. The room that this takes on the stack is free again before it goes on.
#[inline(never)]
pub(crate) fn begin<F>(mut place: Pin<&mut Option<F>>, step: impl FnOnce() -> F) -> Pin<&mut F> {
    place.set(Some(step()));
    place.as_pin_mut().unwrap_or_else(|| unreachable!("it was put there just now"))
}
