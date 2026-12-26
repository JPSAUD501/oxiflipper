// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::future::poll_fn;
use core::task::{Context, Poll};

use crate::WakerSlot;

/// What a work asks the person while it goes on, and what they say. The work has one side, and whoever has the screen
/// the other.
///
/// A yes is to the question that the person saw. The next one may be on its way to the screen as they answer the one
/// before, so an answer only counts once the screen has the last of them.
#[derive(Debug, Default)]
pub struct Asking {
    is_open: Cell<bool>,
    /// How many questions the screen does not have yet.
    unseen: Cell<u8>,
    answer: Cell<Option<bool>>,
    waker: WakerSlot,
}

impl Asking {
    pub const fn new() -> Self {
        Self { is_open: Cell::new(false), unseen: Cell::new(0), answer: Cell::new(None), waker: WakerSlot::new() }
    }

    /// For the work, right before it tells its question. The one before gets no answer any more.
    pub fn ask(&self) {
        self.unseen.set(self.unseen.get().saturating_add(1));
        self.is_open.set(true);
        self.answer.set(None);
    }

    /// Nobody needs an answer any more.
    pub fn close(&self) {
        self.is_open.set(false);
        self.answer.set(None);
    }

    /// Ready with a yes or a no, once.
    pub fn poll_answer(&self, cx: &mut Context<'_>) -> Poll<bool> {
        match self.answer.take() {
            Some(is_yes) => Poll::Ready(is_yes),
            None => {
                self.waker.register(cx.waker());
                Poll::Pending
            }
        }
    }

    pub async fn answer(&self) -> bool {
        poll_fn(|cx| self.poll_answer(cx)).await
    }

    /// For whoever has the screen: it got a question.
    pub fn seen(&self) {
        self.unseen.set(self.unseen.get().saturating_sub(1));
    }

    /// Whether the person sees a question that waits for them. Then it is time to ask the shell what they said.
    pub fn is_open(&self) -> bool {
        self.is_open.get() && self.unseen.get() == 0
    }

    pub fn give(&self, is_yes: bool) {
        if self.is_open() {
            self.is_open.set(false);
            self.answer.set(Some(is_yes));
            self.waker.wake();
        }
    }
}
