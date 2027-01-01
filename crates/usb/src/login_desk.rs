// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    task::{Context, Poll},
};

use embassy_sync::waitqueue::WakerRegistration;
use embassy_time::{Duration, Instant};
use oxiflipper_u2f::Packet;

use crate::{Computer, Gone, SecurityKey, has_passed};

/// How long a computer has to take a packet. One that listens does it within 5 ms, because it asks that often. Without a
/// program that listens Linux asks for none at all, and what waits is for nobody. A starting point.
const LISTENS_WITHIN: Duration = Duration::from_millis(500);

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

/// One [`play`](LoginDesk::play).
struct Playing<'k> {
    there: Option<There<'k>>,
    going: Option<Going>,
}

/// A packet on its way to the computer, until it took it.
struct Going {
    /// None once the hardware has it.
    packet: Option<Packet>,
    until: Instant,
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

    /// For the role: moves packets until it is dropped.
    pub async fn play(&self, key: SecurityKey<'_>) -> ! {
        let mut playing = Playing { there: None, going: None };
        poll_fn(|cx| self.poll_play(cx, key, &mut playing)).await
    }

    fn poll_play<'k>(&'k self, cx: &mut Context<'_>, key: SecurityKey<'_>, playing: &mut Playing<'k>) -> Poll<!> {
        loop {
            if key.line().watch(cx) != Computer::Here {
                *playing = Playing { there: None, going: None };
                return Poll::Pending;
            }
            playing.there.get_or_insert_with(|| self.arrives());
            self.0.borrow_mut().role.register(cx.waker());
            if self.0.borrow().heard.is_none()
                && let Poll::Ready(Ok(packet)) = key.poll_read(cx)
            {
                self.change(|state| state.heard = Some(packet));
                continue;
            }
            if playing.going.is_none() {
                let next = self.0.borrow_mut().next();
                playing.going =
                    next.map(|packet| Going { packet: Some(packet), until: Instant::now() + LISTENS_WITHIN });
            }
            let Some(Going { packet, until }) = &mut playing.going else { return Poll::Pending };
            let moved = match packet {
                Some(packet) => key.poll_write(cx, packet),
                None => key.poll_settle(cx),
            };
            let is_taken = moved == Poll::Ready(Ok(()));
            if is_taken && packet.take().is_some() {
                continue;
            }
            if !is_taken && !has_passed(cx, *until) {
                return Poll::Pending;
            }
            playing.going = None;
            self.change(|state| state.answer = if is_taken { Answer::Taken } else { Answer::Left });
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
