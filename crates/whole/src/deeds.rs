// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    mem,
    pin::pin,
    task::{Context, Poll},
};

use oxiflipper_ports::{
    WakerSlot,
    machine::{Deed, Told, Trouble},
};

type Result = core::result::Result<Told, Trouble>;

/// One deed at a time, between the job that asks and the task that does it.
///
/// It is of one user, as a desk of the card is: one that gives up while another waits would take the deed of that one
/// with it.
pub struct Deeds {
    state: RefCell<State>,
    /// Who does it.
    doer: WakerSlot,
    /// Who asked.
    asker: WakerSlot,
}

enum State {
    Idle,
    Asked(Deed),
    Doing {
        what: Deed,
        /// How far it is, when that is news.
        far: Option<(u32, u32)>,
        is_wanted: bool,
    },
    Over(Deed, Result),
}

impl Deeds {
    #[allow(clippy::new_without_default, reason = "there is one, and it is made once")]
    pub const fn new() -> Self {
        Self { state: RefCell::new(State::Idle), doer: WakerSlot::new(), asker: WakerSlot::new() }
    }

    /// As [`Machine::poll_do`](oxiflipper_ports::machine::Machine::poll_do).
    pub fn poll_do(&self, cx: &mut Context<'_>, what: &Deed, progress: &mut dyn FnMut(u32, u32)) -> Poll<Result> {
        let news = {
            let state = &mut *self.state.borrow_mut();
            match state {
                State::Over(which, _) if which == what => {
                    if let State::Over(_, told) = mem::replace(state, State::Idle) {
                        return Poll::Ready(told);
                    }
                    None
                }
                // Nobody comes back for the answer to something else.
                State::Idle | State::Over(..) => {
                    *state = State::Asked(*what);
                    self.doer.wake();
                    None
                }
                // An erase goes on when its job is gone, and the same one again is this one.
                State::Doing { what: which, far, is_wanted } if which == what && (*is_wanted || cannot_stop(what)) => {
                    *is_wanted = true;
                    far.take()
                }
                // Another one still ends.
                State::Doing { .. } | State::Asked(_) => None,
            }
        };
        self.asker.register(cx.waker());
        // Whoever hears it may ask for something at once.
        if let Some((done, total)) = news {
            progress(done, total);
        }
        Poll::Pending
    }

    /// As [`Machine::give_up`](oxiflipper_ports::machine::Machine::give_up).
    pub fn give_up(&self) {
        match &mut *self.state.borrow_mut() {
            State::Doing { is_wanted, .. } => *is_wanted = false,
            state => *state = State::Idle,
        }
        self.doer.wake();
    }

    /// Does what is asked, for as long as the device is on. What nobody waits for any more is dropped where it is, unless
    /// it erases.
    pub async fn serve(&self, act: impl AsyncFn(Deed, &dyn Fn(u32, u32)) -> Result) -> ! {
        loop {
            let what = poll_fn(|cx| self.poll_next(cx)).await;
            let told = {
                let far = |done, total| self.is_at(done, total);
                let mut work = pin!(act(what, &far));
                poll_fn(|cx| {
                    self.doer.register(cx.waker());
                    if self.is_dropped() { Poll::Ready(None) } else { work.as_mut().poll(cx).map(Some) }
                })
                .await
                // The work is dropped here, so all that it had rests before anybody hears that it is over.
            };
            let is_wanted = matches!(&*self.state.borrow(), State::Doing { is_wanted: true, .. });
            let next = told.filter(|_| is_wanted).map_or(State::Idle, |told| State::Over(what, told));
            self.state.replace(next);
            self.asker.wake();
        }
    }

    fn poll_next(&self, cx: &mut Context<'_>) -> Poll<Deed> {
        let state = &mut *self.state.borrow_mut();
        if let State::Asked(what) = *state {
            *state = State::Doing { what, far: None, is_wanted: true };
            return Poll::Ready(what);
        }
        self.doer.register(cx.waker());
        Poll::Pending
    }

    fn is_dropped(&self) -> bool {
        matches!(&*self.state.borrow(), State::Doing { what, is_wanted: false, .. } if !cannot_stop(what))
    }

    fn is_at(&self, done: u32, total: u32) {
        if let State::Doing { far, .. } = &mut *self.state.borrow_mut() {
            *far = Some((done, total));
        }
        self.asker.wake();
    }
}

const fn cannot_stop(what: &Deed) -> bool {
    matches!(what, Deed::Erase(_))
}
