// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::future::{Future as _, poll_fn};
use core::pin::pin;
use core::task::{Context, Poll};

use oxiflipper_ports::WakerSlot;

/// Where two tasks meet that cannot call each other: one asks for something, and the other does it and says what came of
/// it. One thing is asked at a time.
///
/// Whoever asks can be dropped while it waits. What was asked for is dropped then too, where that waits.
pub struct Errands<A, S> {
    asked: Cell<Option<A>>,
    said: Cell<Option<S>>,
    /// Another one with each question, and with each that nobody waits for any more.
    number: Cell<u32>,
    doer: WakerSlot,
    asker: WakerSlot,
}

/// Somebody waits for an answer. Nobody does it any more once this is dropped.
pub(crate) struct Asking<'e, A, S>(pub &'e Errands<A, S>);

impl<A, S> Drop for Asking<'_, A, S> {
    fn drop(&mut self) {
        self.0.begin(None);
    }
}

impl<A, S> Default for Errands<A, S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A, S> Errands<A, S> {
    pub const fn new() -> Self {
        Self {
            asked: Cell::new(None),
            said: Cell::new(None),
            number: Cell::new(0),
            doer: WakerSlot::new(),
            asker: WakerSlot::new(),
        }
    }

    pub(crate) fn begin(&self, asked: Option<A>) {
        self.number.set(self.number.get().wrapping_add(1));
        self.said.set(None);
        self.asked.set(asked);
        self.doer.wake();
    }

    pub async fn ask(&self, what: A) -> S {
        self.begin(Some(what));
        let _asking = Asking(self);
        poll_fn(|cx| self.poll_said(cx)).await
    }

    pub(crate) fn poll_said(&self, cx: &mut Context<'_>) -> Poll<S> {
        self.poll_asker(cx, || self.said.take())
    }

    /// Ready once this is there, for the task that asks.
    pub(crate) fn poll_asker<T>(&self, cx: &mut Context<'_>, look: impl FnOnce() -> Option<T>) -> Poll<T> {
        self.asker.register(cx.waker());
        look().map_or(Poll::Pending, Poll::Ready)
    }

    pub(crate) fn wake_asker(&self) {
        self.asker.wake();
    }

    /// Answers whoever waits now, in place of the one who does it.
    pub(crate) fn say(&self, said: S) {
        self.said.set(Some(said));
        self.wake_asker();
    }

    /// Does what is asked for, one after the other.
    pub async fn run(&self, mut does: impl AsyncFnMut(A) -> S) -> ! {
        loop {
            let what = poll_fn(|cx| self.poll(cx, || self.asked.take())).await;
            let number = self.number.get();
            let said = {
                let mut doing = pin!(does(what));
                poll_fn(|cx| {
                    if self.poll(cx, || (self.number.get() != number).then_some(())).is_ready() {
                        return Poll::Ready(None);
                    }
                    doing.as_mut().poll(cx).map(Some)
                })
                .await
            };
            if let Some(said) = said {
                self.say(said);
            }
        }
    }

    fn poll<T>(&self, cx: &mut Context<'_>, look: impl FnOnce() -> Option<T>) -> Poll<T> {
        self.doer.register(cx.waker());
        look().map_or(Poll::Pending, Poll::Ready)
    }
}
