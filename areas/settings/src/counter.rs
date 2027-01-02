// SPDX-License-Identifier: GPL-3.0-only

//! Where what a program asks about the settings meets the code that answers it: see [`answer`](crate::answer). On a computer
//! that is in the program. In the firmware it comes from the card when somebody asks, and until it is there the question
//! stays where it is.

use core::{
    cell::Cell,
    future::poll_fn,
    task::{Context, Poll},
};

use oxiflipper_ports::WakerSlot;
use oxiflipper_protocol::{
    Knows, Operations, Written,
    oxi::{AlarmAnswerAnswer, AlarmAnswerResult, Operation, ProblemCode, Reply, Request},
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{App, Shell};

use crate::Ringer;

/// What [`answer`](crate::answer) is. It reads the request and has what writes the reply.
pub type Answer<A> =
    fn(&mut Shell<A>, &Request<'_>, Stamp, &mut dyn FnMut(Written<Reply<'_>>)) -> Result<(), ProblemCode>;

/// What [`answer`](crate::answer) knows.
pub(crate) struct AboutSettings;

impl Knows for AboutSettings {
    const KNOWN: Operations = Operations::of(&[
        Operation::SettingsList,
        Operation::SettingsGet,
        Operation::SettingsSet,
        Operation::AlarmList,
        Operation::AlarmSave,
        Operation::AlarmDelete,
    ]);
}

/// Whether [`Answers::code`] has the answer to this one.
pub const fn is_for_counter(operation: Operation) -> bool {
    AboutSettings::KNOWN.has(operation)
}

/// An alarm that rings is answered without a card too, and so is whoever turns the device off.
pub fn answer_at_once<A: App>(
    (shell, ringer): (&mut Shell<A>, &mut Ringer),
    request: &Request<'_>,
    now: Stamp,
    give: &mut dyn FnMut(Reply<'_>),
) -> Result<(), ProblemCode> {
    match request {
        Request::AlarmAnswer(asked) => {
            let rings_in = ringer.answer(shell, asked.answer == AlarmAnswerAnswer::Later, now)?;
            give(Reply::AlarmAnswer(AlarmAnswerResult { rings_in }));
        }
        // The answer goes out while the display still says goodbye.
        Request::DeviceOff => {
            shell.turn_off_for_program()?;
            give(Reply::DeviceOff);
        }
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(())
}

/// Who has the code.
pub enum Answers<A: App + 'static> {
    Here(Answer<A>),
    FromCard(&'static Counter<A>),
}

impl<A: App> Answers<A> {
    /// None while it is on its way. Whoever brings it says when to ask again.
    pub fn code(&self) -> Option<Result<Answer<A>, ProblemCode>> {
        match self {
            Self::Here(answer) => Some(Ok(*answer)),
            Self::FromCard(counter) => counter.code(),
        }
    }
}

/// For the tasks of one executor.
pub struct Counter<A: App> {
    state: Cell<State<A>>,
    is_used: Cell<bool>,
    wanted: WakerSlot,
}

enum State<A: App> {
    Closed,
    Wanted,
    Open(Answer<A>),
    /// It did not come, and whoever asked did not hear it yet.
    Refused(ProblemCode),
}

impl<A: App> Counter<A> {
    pub const fn new() -> Self {
        Self { state: Cell::new(State::Closed), is_used: Cell::new(false), wanted: WakerSlot::new() }
    }

    fn code(&self) -> Option<Result<Answer<A>, ProblemCode>> {
        let (next, code) = match self.state.replace(State::Closed) {
            State::Closed => {
                self.wanted.wake();
                (State::Wanted, None)
            }
            State::Wanted => (State::Wanted, None),
            State::Open(answer) => {
                self.is_used.set(true);
                (State::Open(answer), Some(Ok(answer)))
            }
            State::Refused(code) => (State::Closed, Some(Err(code))),
        };
        self.state.set(next);
        code
    }

    /// Waits until somebody wants the code, for whoever brings it.
    pub async fn wanted(&self) {
        poll_fn(|cx: &mut Context<'_>| {
            self.wanted.register(cx.waker());
            let state = self.state.replace(State::Closed);
            let is_wanted = matches!(state, State::Wanted);
            self.state.set(state);
            if is_wanted { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    /// It does not come, for whoever wants it now.
    pub fn refuse(&self, why: ProblemCode) {
        self.state.set(State::Refused(why));
    }

    /// The code is there for as long as what this gives.
    pub fn open(&self, answer: Answer<A>) -> Open<'_, A> {
        self.state.set(State::Open(answer));
        self.is_used.set(true);
        Open(self)
    }
}

impl<A: App> Default for Counter<A> {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Open<'c, A: App>(&'c Counter<A>);

impl<A: App> Open<'_, A> {
    /// Whether anybody asked for it since this was called last. Nobody else brings it back, so it is worth a while.
    pub fn was_used(&self) -> bool {
        self.0.is_used.take()
    }
}

impl<A: App> Drop for Open<'_, A> {
    fn drop(&mut self) {
        self.0.state.set(State::Closed);
    }
}
