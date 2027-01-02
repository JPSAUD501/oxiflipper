// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{RefCell, RefMut},
    convert::Infallible,
    future::{Future, poll_fn},
    mem,
    task::{Context, Poll},
};

use oxiflipper_kit::{
    Ban, By, Came, Ending, Leaves, Nature, Part, Refusal,
    nfc::{Cycles, Frame, Front, Listen, Technology},
};
use oxiflipper_ports::WakerSlot;
use oxiflipper_sandbox::{Act, Can, Window};

use crate::signs::{End, Signs};

/// Where the app, whoever runs it and whoever has the radio meet. It leads to nothing in a driver, so it stays while one
/// goes and the other comes.
pub struct Desk {
    pub(crate) signs: Signs,
    state: RefCell<State>,
    worker: WakerSlot,
    app: WakerSlot,
    rests: WakerSlot,
    bringer: WakerSlot,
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

impl Job {
    const fn can(self) -> Can {
        match self {
            Self::Act(_) => Can::NFC_TAG,
            Self::Steps | Self::Watch | Self::Hold => Can::NFC_READS,
        }
    }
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
            signs: Signs::new(),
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
            bringer: WakerSlot::new(),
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
            self.begin_anew(false);
            self.signs.end(End::Ended(Ending::Stopped));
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
        self.begin_anew(false);
        self.signs.end(End::Lost(refusal));
    }

    /// The app is over, and so is all that it did with the radio. It is ready when nothing goes on.
    pub async fn close(&self) {
        self.stop();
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
        self.bringer.wake();
        self.signs.wake();
    }

    fn begin_anew(&self, is_card: bool) {
        self.signs.start(is_card);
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

/// For whoever brings the code of the two sides.
impl Desk {
    /// Who answers what the app wants of `wanted`. A tag that is at work does, as the search for cards begins after it.
    pub fn answers(&self, wanted: Can) -> Can {
        if wanted == Can::NFC_ASKS && self.is_card() { Can::NFC_TAG } else { wanted }
    }

    /// Ready when another side has to be there than this one, for a reason that is not a new wish of the app.
    pub fn poll_comes(&self, cx: &Context<'_>, there: Can) -> Poll<Can> {
        self.bringer.register(cx.waker());
        match self.job(Can::NFC) {
            Some((_, job)) if !there.has(job.can()) => Poll::Ready(job.can()),
            _ => Poll::Pending,
        }
    }

    /// How it ended, for an app that hears of it from nobody, as no side is there.
    pub fn take_end(&self) -> Option<(Part, Result<Ending, Refusal>)> {
        self.signs.take(true).and_then(|said| said.end()).map(|end| (Part::Nfc, end.result()))
    }

    /// The side that was there is gone, and the field is off. What the app searches for goes on with the next one, which
    /// hears of the lock by itself.
    pub fn is_gone(&self) {
        let mut state = self.state();
        state.is_locked = false;
        if state.begun.is_none() {
            return;
        }
        state.end(Refusal::NotAllowed(Ban::Key));
        drop(state);
        self.begin_anew(false);
        self.signs.end(End::Ended(Ending::Stopped));
    }
}

/// What both sides do with it in the same way.
impl Desk {
    /// Passes on what the person does.
    pub(crate) async fn watches(&self, window: &Window) -> Infallible {
        let mut act = |act| match act {
            Act::Locks(is_locked) => self.lock(is_locked),
            Act::Leaves(how) => self.leave(how),
            Act::Key(_) => {}
        };
        window.watch(&mut act).await
    }

    pub(crate) fn stops(&self, part: Part) {
        if part == Part::Nfc {
            self.stop();
        }
    }

    pub(crate) fn keeps(&self, part: Part) -> Result<(), Refusal> {
        if part == Part::Nfc { self.keep_sending() } else { Err(Refusal::NotPossible) }
    }
}

/// For the app.
impl Desk {
    pub(crate) fn is_locked(&self) -> bool {
        self.state().is_locked
    }

    pub(crate) fn is_card(&self) -> bool {
        matches!(self.state().begun, Some(Does::IsCard(_)))
    }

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
            self.begin_anew(false);
        }
        Ok(())
    }

    pub(crate) fn begin(&self, does: Does) -> Result<(), Refusal> {
        self.check()?;
        let mut state = self.state();
        state.end(Refusal::NotAllowed(Ban::Key));
        state.begun = Some(does);
        drop(state);
        self.begin_anew(matches!(does, Does::IsCard(_)));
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
        self.begin_anew(false);
    }

    /// Puts a step on the desk, for who [waits](Self::came_of_it) for it then.
    pub(crate) fn ask(&self, mail: Mail) -> Result<(), Refusal> {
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

    /// What comes of the step. Nobody answers it any more once this is dropped.
    pub(crate) async fn came_of_it(&self, then: &mut dyn FnMut(Came, &Frame)) -> Result<(), Refusal> {
        struct Asked<'d>(&'d Desk);

        impl Drop for Asked<'_> {
            fn drop(&mut self) {
                self.0.state().mail = Mail::Nothing;
            }
        }

        let _asked = Asked(self);
        poll_fn(|cx| {
            self.app.register(cx.waker());
            match &self.state().mail {
                Mail::Came(came) => {
                    Poll::Ready(came.as_ref().map(|(came, frame)| then(*came, frame)).map_err(|why| *why))
                }
                _ => Poll::Pending,
            }
        })
        .await
    }
}

/// For whoever has the radio.
impl Desk {
    /// The next job with its number, when there is one that these can do.
    pub(crate) fn job(&self, can: Can) -> Option<(u32, Job)> {
        let state = self.state();
        let job = match (state.begun, state.listens) {
            (Some(Does::Reads), _) | (None, Some(Listens::Cards)) => Job::Steps,
            (Some(Does::Holds), _) => Job::Hold,
            (Some(Does::IsCard(front)), _) => Job::Act(front),
            (None, Some(Listens::Field)) => Job::Watch,
            (None, None) => return None,
        };
        (state.is_wanted() && can.has(job.can())).then_some((state.number, job))
    }

    /// Until the app wants something of the radio that these can do.
    pub async fn wanted(&self, can: Can) {
        poll_fn(|cx| {
            self.worker.register(cx.waker());
            if self.job(can).is_some() { Poll::Ready(()) } else { Poll::Pending }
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
