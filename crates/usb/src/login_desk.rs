// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    task::{Context, Poll},
};

use embassy_futures::select::select3;
use embassy_sync::waitqueue::WakerRegistration;
use embassy_time::{Duration, Timer, with_timeout};
use embassy_usb::driver::{Driver, Endpoint, EndpointAddress, EndpointIn, EndpointOut};
use oxiflipper_u2f::Packet;

use crate::{Gone, SecurityKey};

/// How long a computer has to take a packet. One that listens does it within 5 ms, because it asks that often. Without a
/// program that listens Linux asks for none at all, and what waits is for nobody. A starting point.
const LISTENS_WITHIN: Duration = Duration::from_millis(500);
/// How often to look whether it took one.
const LOOKS: Duration = Duration::from_millis(1);

/// Between a role that is a security key and whoever answers for it, who go on apart from each other.
///
/// What one computer said is not there any more when the next one comes, also when both came and went before anybody
/// looked.
pub struct LoginDesk(RefCell<State>);

struct State {
    is_here: bool,
    /// Whoever answers knows of this computer, and not only of the one before.
    is_known: bool,
    heard: Option<Packet>,
    answer: Answer,
    /// Whoever answers.
    key: WakerRegistration,
    role: WakerRegistration,
}

#[derive(Clone, Copy)]
enum Answer {
    /// The computer has all.
    Taken,
    Waits(Packet),
    /// It is on its way.
    Goes,
    /// No program was there to take it.
    Left,
}

/// A computer sees the key, until this is dropped.
struct There<'k>(&'k LoginDesk);

impl Default for LoginDesk {
    fn default() -> Self {
        Self::new()
    }
}

impl LoginDesk {
    pub const fn new() -> Self {
        Self(RefCell::new(State {
            is_here: false,
            is_known: false,
            heard: None,
            answer: Answer::Taken,
            key: WakerRegistration::new(),
            role: WakerRegistration::new(),
        }))
    }

    /// For whoever answers. Forgets what was there before.
    pub fn begin(&self) {
        self.0.borrow_mut().is_alone();
    }

    /// Ready when this is not so any more: whether there is a computer. One that left and came back, or that another one
    /// took the place of, is gone first.
    pub fn poll_change(&self, context: &mut Context<'_>, is_here: bool) -> Poll<()> {
        let mut state = self.0.borrow_mut();
        if is_here && !state.is_known {
            return Poll::Ready(());
        }
        if !is_here && state.is_here {
            state.is_known = true;
            return Poll::Ready(());
        }
        state.key.register(context.waker());
        Poll::Pending
    }

    /// The next packet from the computer.
    pub fn poll_read(&self, context: &mut Context<'_>) -> Poll<Packet> {
        let mut state = self.0.borrow_mut();
        if state.is_known
            && let Some(packet) = state.heard.take()
        {
            state.role.wake();
            return Poll::Ready(packet);
        }
        state.key.register(context.waker());
        Poll::Pending
    }

    /// Ready when it took the packet, so when the computer has the one before it. When no program listens there, this or
    /// the next [`poll_sent`](Self::poll_sent) says so once.
    pub fn poll_write(&self, context: &mut Context<'_>, packet: &Packet) -> Poll<Result<(), Gone>> {
        let sent = self.poll_sent(context);
        if sent == Poll::Ready(Ok(())) {
            let mut state = self.0.borrow_mut();
            state.answer = Answer::Waits(*packet);
            state.role.wake();
        }
        sent
    }

    /// Ready when the computer has all of them.
    pub fn poll_sent(&self, context: &mut Context<'_>) -> Poll<Result<(), Gone>> {
        let mut state = self.0.borrow_mut();
        if !state.is_known {
            return Poll::Ready(Err(Gone));
        }
        match state.answer {
            Answer::Taken => Poll::Ready(Ok(())),
            Answer::Left => {
                state.answer = Answer::Taken;
                Poll::Ready(Err(Gone))
            }
            Answer::Waits(_) | Answer::Goes => {
                state.key.register(context.waker());
                Poll::Pending
            }
        }
    }

    /// For the role: moves packets until it is dropped. `is_empty` says of an endpoint whether the computer took what was
    /// in it, which Embassy tells nobody. The other roles write an empty packet after it to find out, and here every
    /// program would get that one too.
    pub async fn play<'d, D: Driver<'d>>(&self, key: SecurityKey<'d, D>, is_empty: impl Fn(EndpointAddress) -> bool) {
        let SecurityKey { mut from_computer, mut to_computer, line } = key;
        loop {
            line.here().await;
            let _there = self.arrives();
            let hear = async {
                loop {
                    self.until(|state| state.heard.is_none().then_some(())).await;
                    let mut packet = [0; _];
                    if line.while_here(from_computer.read_transfer(&mut packet)).await.is_err() {
                        return line.gone().await;
                    }
                    self.change(|state| state.heard = Some(packet));
                }
            };
            let say = async {
                loop {
                    let packet = self.until(State::next).await;
                    let taken = async {
                        line.while_here(to_computer.write_transfer(&packet, false)).await?;
                        while !is_empty(to_computer.info().addr) {
                            Timer::after(LOOKS).await;
                        }
                        Ok::<_, Gone>(())
                    };
                    let is_taken = matches!(with_timeout(LISTENS_WITHIN, taken).await, Ok(Ok(())));
                    self.change(|state| state.answer = if is_taken { Answer::Taken } else { Answer::Left });
                }
            };
            select3(line.gone(), hear, say).await;
        }
    }

    fn arrives(&self) -> There<'_> {
        self.change(|state| {
            state.is_alone();
            state.is_here = true;
        });
        There(self)
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.0.borrow_mut();
        change(&mut state);
        state.key.wake();
    }

    /// Only the task of the role waits here.
    async fn until<T>(&self, mut look: impl FnMut(&mut State) -> Option<T>) -> T {
        poll_fn(|context| {
            let mut state = self.0.borrow_mut();
            if let Some(found) = look(&mut state) {
                return Poll::Ready(found);
            }
            state.role.register(context.waker());
            Poll::Pending
        })
        .await
    }
}

impl State {
    fn is_alone(&mut self) {
        (self.is_here, self.is_known, self.heard, self.answer) = (false, false, None, Answer::Taken);
    }

    fn next(&mut self) -> Option<Packet> {
        let Answer::Waits(packet) = self.answer else { return None };
        self.answer = Answer::Goes;
        Some(packet)
    }
}

impl Drop for There<'_> {
    fn drop(&mut self) {
        self.0.change(State::is_alone);
    }
}
