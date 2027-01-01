// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{RefCell, RefMut},
    future::{Future, poll_fn},
    mem,
    task::{Context, Poll},
};

use oxiflipper_kit::{
    Ban, By, Came, Ending, Leaves, Nature, News, Refusal,
    nfc::{Cycles, Frame, Front, Listen, Technology},
};
use oxiflipper_ports::WakerSlot;

use crate::shared::{End, Shared};

/// Where the app, whoever runs it and whoever has the radio meet.
pub struct Desk {
    pub(crate) shared: Shared,
    state: RefCell<State>,
    worker: WakerSlot,
    app: WakerSlot,
    rests: WakerSlot,
}

struct State {
    listens: Option<Listens>,
    begun: Option<Does>,
    /// What the app begins next takes no key, so it may send at any moment.
    keeps: bool,
    is_locked: bool,
    taken: Option<By>,
    /// Another one each time that there is something else to do.
    number: u32,
    mail: Mail,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Listens {
    Cards,
    Field,
}

/// What a key begins.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Does {
    Reads,
    Holds,
    IsCard(Front),
}

/// What the app waits for. There is one, because the app stands still meanwhile.
pub(crate) enum Mail {
    Nothing,
    Say(Say),
    TurnOff(Cycles),
    /// Whoever has the radio has it.
    Taken,
    Came(Result<(Came, Frame), Refusal>),
}

/// A [`Send`](oxiflipper_kit::nfc::Send) with a frame of its own.
pub(crate) struct Say {
    pub technology: Technology,
    pub frame: Frame,
    pub gap: Cycles,
    pub listen: Listen,
}

/// What the radio does next.
#[derive(Clone, Copy)]
pub(crate) enum Job {
    /// Both for an app that only looks and for one that is a reader.
    Steps,
    Watch,
    Hold,
    Act(Front),
}

impl Default for Desk {
    fn default() -> Self {
        Self::new()
    }
}

/// For whoever runs the app.
impl Desk {
    pub const fn new() -> Self {
        Self {
            shared: Shared::new(),
            state: RefCell::new(State {
                listens: None,
                begun: None,
                keeps: false,
                is_locked: false,
                taken: None,
                number: 0,
                mail: Mail::Nothing,
            }),
            worker: WakerSlot::new(),
            app: WakerSlot::new(),
            rests: WakerSlot::new(),
        }
    }

    fn state(&self) -> RefMut<'_, State> {
        self.state.borrow_mut()
    }

    /// Whether something goes out, or may at any moment, so the person has to see it and can stop it with Back.
    pub fn is_sending(&self) -> bool {
        let state = self.state();
        state.begun.is_some() || state.keeps
    }

    /// The person does something that ends what they have to watch.
    pub fn leave(&self, how: Leaves) {
        if Nature::Sends.ends_with(how) && self.is_sending() {
            let mut state = self.state();
            state.keeps = false;
            state.end(Refusal::NotAllowed(Ban::Key));
            drop(state);
            self.begin_anew(None);
            self.shared.end(End::Ended(Ending::Stopped));
        }
    }

    /// While the device is locked nothing goes on, and what listens begins again after it.
    pub fn lock(&self, is_locked: bool) {
        if is_locked {
            self.leave(Leaves::Lock);
        }
        let mut state = self.state();
        if mem::replace(&mut state.is_locked, is_locked) == is_locked {
            return;
        }
        state.end(Refusal::NotAllowed(Ban::Locked));
        drop(state);
        self.wake();
    }

    /// Somebody else needs the radio more. The app loses it, and gets none until [`give_back`](Self::give_back).
    pub fn take_away(&self, by: By) {
        self.state().taken = Some(by);
        self.lose(Refusal::InUse(by));
    }

    pub fn give_back(&self) {
        self.state().taken = None;
    }

    /// The radio is not to be had for what the app wants now. It may try again.
    pub fn lose(&self, refusal: Refusal) {
        let mut state = self.state();
        if state.listens.is_none() && state.begun.is_none() && !state.keeps {
            return;
        }
        (state.listens, state.keeps) = (None, false);
        state.end(refusal);
        drop(state);
        self.begin_anew(None);
        self.shared.end(End::Lost(refusal));
    }

    /// What the app hears next. It takes nothing when it is dropped before that.
    pub async fn news<'f>(&self, frame: &'f mut Frame) -> News<'f> {
        let mut free = Some(frame);
        poll_fn(move |cx| {
            let is_locked = self.state().is_locked;
            let Some(frame) = free.take() else { return Poll::Pending };
            if !self.shared.has_next(cx.waker(), is_locked) {
                free = Some(frame);
                return Poll::Pending;
            }
            self.shared.next(frame, is_locked).map_or(Poll::Pending, Poll::Ready)
        })
        .await
    }

    /// Ready when nothing goes on. Whoever closes the app waits for it.
    pub async fn rests(&self) {
        poll_fn(|cx| {
            self.rests.register(cx.waker());
            if self.state().is_wanted() { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
    }

    fn wake(&self) {
        self.worker.wake();
        self.app.wake();
        self.rests.wake();
        self.shared.wake();
    }

    fn begin_anew(&self, card: Option<Front>) {
        self.shared.start(card);
        self.wake();
    }
}

impl State {
    /// Ends what a key began, and what the app waits for.
    fn end(&mut self, refusal: Refusal) {
        self.begun = None;
        if !matches!(self.mail, Mail::Nothing | Mail::Came(_)) {
            self.mail = Mail::Came(Err(refusal));
        }
        self.number = self.number.wrapping_add(1);
    }

    fn is_wanted(&self) -> bool {
        !self.is_locked && self.taken.is_none() && (self.begun.is_some() || self.listens.is_some())
    }
}

/// For the app.
impl Desk {
    fn check(&self) -> Result<(), Refusal> {
        let state = self.state();
        if state.is_locked {
            return Err(Refusal::NotAllowed(Ban::Locked));
        }
        state.taken.map_or(Ok(()), |by| Err(Refusal::InUse(by)))
    }

    /// Something that sends goes on first.
    pub(crate) fn listen(&self, what: Listens) -> Result<(), Refusal> {
        self.check()?;
        let mut state = self.state();
        state.listens = Some(what);
        if state.begun.is_none() {
            state.end(Refusal::NotAllowed(Ban::Key));
            drop(state);
            self.begin_anew(None);
        }
        Ok(())
    }

    pub(crate) fn begin(&self, does: Does) -> Result<(), Refusal> {
        self.check()?;
        let mut state = self.state();
        state.end(Refusal::NotAllowed(Ban::Key));
        state.begun = Some(does);
        drop(state);
        self.begin_anew(if let Does::IsCard(front) = does { Some(front) } else { None });
        Ok(())
    }

    pub(crate) fn keep_sending(&self) -> Result<(), Refusal> {
        self.check()?;
        self.state().keeps = true;
        Ok(())
    }

    /// All of it ends, and the app hears nothing more.
    pub(crate) fn stop(&self) {
        let mut state = self.state();
        (state.listens, state.keeps) = (None, false);
        state.end(Refusal::NotAllowed(Ban::Key));
        drop(state);
        self.begin_anew(None);
    }

    fn ask(&self, mail: Mail) -> Result<(), Refusal> {
        let mut state = self.state();
        let is_reader = match state.begun {
            Some(does) => does == Does::Reads,
            None => state.listens == Some(Listens::Cards) && !state.is_locked,
        };
        if !is_reader {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        state.mail = mail;
        drop(state);
        self.worker.wake();
        Ok(())
    }

    /// Puts a step on the desk and waits for what comes of it. Nobody answers it any more once this is dropped.
    pub(crate) async fn step(&self, mail: Mail) -> Result<(Came, Frame), Refusal> {
        struct Asked<'d>(&'d Desk);

        impl Drop for Asked<'_> {
            fn drop(&mut self) {
                self.0.state().mail = Mail::Nothing;
            }
        }

        self.ask(mail)?;
        let _asked = Asked(self);
        poll_fn(|cx| {
            self.app.register(cx.waker());
            let mut state = self.state();
            match mem::replace(&mut state.mail, Mail::Nothing) {
                Mail::Came(came) => Poll::Ready(came),
                mail => {
                    state.mail = mail;
                    Poll::Pending
                }
            }
        })
        .await
    }
}

/// For whoever has the radio.
impl Desk {
    /// The next job with its number, when there is one.
    pub(crate) fn job(&self) -> Option<(u32, Job)> {
        let state = self.state();
        let job = match (state.begun, state.listens) {
            (Some(Does::Reads), _) | (None, Some(Listens::Cards)) => Job::Steps,
            (Some(Does::Holds), _) => Job::Hold,
            (Some(Does::IsCard(front)), _) => Job::Act(front),
            (None, Some(Listens::Field)) => Job::Watch,
            (None, None) => return None,
        };
        state.is_wanted().then_some((state.number, job))
    }

    /// Until the app wants something of the radio.
    pub async fn wanted(&self) {
        poll_fn(|cx| {
            self.worker.register(cx.waker());
            if self.state().is_wanted() { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    /// Ready when the job with this number is not to be done any more.
    pub(crate) fn changed(&self, number: u32) -> impl Future<Output = ()> {
        poll_fn(move |cx| {
            self.worker.register(cx.waker());
            if self.state().number == number { Poll::Pending } else { Poll::Ready(()) }
        })
    }

    /// Takes the step that the app wants.
    pub(crate) fn poll_step(&self, cx: &mut Context<'_>) -> Poll<Mail> {
        self.worker.register(cx.waker());
        let mut state = self.state();
        match state.mail {
            Mail::Say(_) | Mail::TurnOff(_) => Poll::Ready(mem::replace(&mut state.mail, Mail::Taken)),
            _ => Poll::Pending,
        }
    }

    pub(crate) fn came(&self, came: Came, frame: Frame) {
        let mut state = self.state();
        if let Mail::Taken = state.mail {
            state.mail = Mail::Came(Ok((came, frame)));
        }
        drop(state);
        self.app.wake();
    }
}
