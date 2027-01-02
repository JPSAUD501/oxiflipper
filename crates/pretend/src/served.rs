// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_ports::{Ask, Card, Errands, Here, Missed, Stand, Stop, Stopped, ask};
use oxiflipper_storage::File;

/// Whoever serves the card, and the one stack for what is short. An errand runs to its end in one go, and while it waits
/// this goes on, which is all that an errand can wait for.
pub struct Served<'a> {
    serves: RefCell<Pin<Box<dyn Future<Output = ()> + 'a>>>,
    waker: RefCell<Waker>,
}

impl<'a> Served<'a> {
    pub fn new<T>(serves: impl Future<Output = T> + 'a) -> Self {
        let serves = Box::pin(async {
            serves.await;
        });
        Self { serves: RefCell::new(serves), waker: RefCell::new(Waker::noop().clone()) }
    }

    /// The task that serves it, for all that is no errand.
    pub async fn task(&self) {
        poll_fn(|cx| {
            self.waker.replace(cx.waker().clone());
            self.poll()
        })
        .await;
    }

    fn poll(&self) -> Poll<()> {
        let waker = self.waker.borrow().clone();
        self.serves.borrow_mut().as_mut().poll(&mut Context::from_waker(&waker))
    }
}

impl Errands for Served<'_> {
    async fn run<T>(&self, stop: &Stop, work: impl FnOnce(Stand<'_>) -> T) -> T {
        work(Stand::new(self, stop))
    }
}

impl Here for Served<'_> {
    fn stand(&self, poll: &mut dyn FnMut(&mut Context<'_>) -> Poll<()>) -> Result<(), Stopped> {
        /// More than any one question takes.
        const TURNS: u32 = 100_000;
        for _ in 0..TURNS {
            if poll(&mut Context::from_waker(Waker::noop())).is_ready() {
                return Ok(());
            }
            assert!(self.poll().is_pending(), "nobody serves the card any more");
        }
        panic!("an errand waits for what does not come");
    }

    fn ask(&self, stop: &Stop, card: &dyn Card, asked: &mut Ask<'_>, opened: Option<&mut File>) -> Result<(), Missed> {
        ask(Stand::new(self, stop), card, asked, opened)
    }
}
