// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{RefCell, RefMut},
    future::{Future, poll_fn},
    mem,
    task::{Context, Poll},
};

use oxiflipper_calls::{Families, NfcNews};
use oxiflipper_design::Line;
use oxiflipper_kit::{
    Ban, By, Came, CardId, Ending, Layer, Leaves, Nature, NfcCard, Refusal, Role,
    nfc::{Cycles, Frame, Front, Listen, Technology, blocks::Message},
};
use oxiflipper_nfc::Bytes;
use oxiflipper_ports::{Permit, WakerSlot};

use crate::shared::{Answer, End, LONGEST_NEWS, Shared, Side};

/// Where the app, whoever runs it and the [`Worker`](crate::Worker) meet.
pub struct Desk {
    pub(crate) shared: Shared,
    state: RefCell<State>,
    worker: WakerSlot,
    app: WakerSlot,
    rests: WakerSlot,
}

struct State {
    listens: Option<Listens>,
    /// The app asked for it just now, and wants to hear of a card that is there already.
    is_fresh: bool,
    begun: Option<Begun>,
    /// What the app begins next takes no key.
    keeps: bool,
    is_locked: bool,
    taken: Option<By>,
    /// How many keys that send are told right now.
    keys: u8,
    /// Another one each time that the worker has something else to do.
    number: u32,
    mail: Mail,
    /// The worker still puts what a reader changed in the file.
    is_keeping: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Listens {
    Cards(Families),
    Field,
}

struct Begun {
    does: Does,
    /// The app was told that it began.
    is_ready: bool,
}

/// What a key begins.
#[derive(Clone)]
pub(crate) enum Does {
    Talks(Technology),
    Reads,
    Holds,
    Writes(Line),
    IsFile(Line),
    IsNtag,
    IsNumber(NfcCard),
    IsProgram { card: NfcCard, history: Bytes<{ Does::LONGEST_HISTORY }> },
    IsFrames(Front),
}

impl Does {
    /// What is left for it of an answer to select, after its own bytes.
    pub const LONGEST_HISTORY: usize = 59;
}

/// What the app waits for. There is one, because the app stands still meanwhile.
#[expect(clippy::large_enum_variant, reason = "there is one of it")]
pub(crate) enum Mail {
    Nothing,
    Save(Line),
    /// What just began is not ready yet.
    Begin,
    BeginNtag(CardId, Bytes<{ Role::LONGEST_MEMORY }>),
    Exchange {
        layer: Layer,
        say: Message,
    },
    Say(Say),
    TurnOff(Cycles),
    /// The worker has it.
    Taken,
    Done(Result<(), Refusal>),
    Answer(Message),
    Came(Came, Frame),
}

/// A [`Send`](oxiflipper_nfc::Send) with a frame of its own.
pub(crate) struct Say {
    pub technology: Technology,
    pub frame: Frame,
    pub gap: Cycles,
    pub listen: Listen,
}

/// What the worker does next.
pub(crate) enum Job {
    Save(Line),
    Listen(Listens, bool),
    Do(Does),
}

/// How a job is over by itself.
pub(crate) enum Outcome {
    Ended(Ending),
    /// It never began.
    Refused(Refusal),
    Lost(Refusal),
}

/// A key is told to the app whose action sends on the picture. What it began goes on after this.
pub struct Key<'d>(&'d Desk);

impl Drop for Key<'_> {
    fn drop(&mut self) {
        self.0.state().keys -= 1;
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
            shared: Shared::new(),
            state: RefCell::new(State {
                listens: None,
                is_fresh: false,
                begun: None,
                keeps: false,
                is_locked: false,
                taken: None,
                keys: 0,
                number: 0,
                mail: Mail::Nothing,
                is_keeping: false,
            }),
            worker: WakerSlot::new(),
            app: WakerSlot::new(),
            rests: WakerSlot::new(),
        }
    }

    fn state(&self) -> RefMut<'_, State> {
        self.state.borrow_mut()
    }

    /// The app hears of a key that sends, for as long as this is there.
    pub fn key(&self, _permit: &impl Permit) -> Key<'_> {
        self.state().keys += 1;
        Key(self)
    }

    /// Whether something goes out, or may at any moment, so the person has to see it and can stop it with Back.
    pub fn is_sending(&self) -> bool {
        let state = self.state();
        state.begun.is_some() || state.keeps
    }

    /// The person does something that ends what they have to watch.
    pub fn leave(&self, how: Leaves) {
        if !Nature::Sends.ends_with(how) {
            return;
        }
        let mut state = self.state();
        let was_ready = state.begun.as_ref().map(|begun| begun.is_ready);
        let kept = mem::take(&mut state.keeps);
        if was_ready.is_none() && !kept {
            return;
        }
        state.end(Refusal::NotAllowed(Ban::Key));
        drop(state);
        if was_ready.is_some() {
            self.shared.set_side(Side::Nothing);
        }
        // What was not ready yet is refused, and the app hears nothing more of it.
        if was_ready != Some(false) || kept {
            self.shared.end(End::Ended(Ending::Stopped));
        }
        self.wake();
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
        if is_locked {
            state.refuse(Refusal::NotAllowed(Ban::Locked));
        }
        state.change();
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
        let is_waiting = state.begun.as_ref().is_some_and(|begun| !begun.is_ready);
        let was_used = state.listens.is_some() || state.begun.is_some() || state.keeps;
        if !was_used {
            return;
        }
        let is_all = !is_waiting || state.listens.is_some() || state.keeps;
        (state.listens, state.keeps) = (None, false);
        state.end(refusal);
        drop(state);
        self.shared.set_side(Side::Nothing);
        if is_all {
            self.shared.end(End::Lost(refusal));
        }
        self.wake();
    }

    /// What the app hears next. It takes nothing when it is dropped before that.
    pub async fn news<'r>(&self, room: &'r mut [u8; LONGEST_NEWS]) -> NfcNews<'r> {
        let mut room = Some(room);
        poll_fn(|cx| {
            let state = self.state();
            let (is_locked, is_keeping) = (state.is_locked, state.is_keeping);
            drop(state);
            let Some(bytes) = room.take() else { return Poll::Pending };
            if !self.shared.has_next(cx.waker(), is_locked, is_keeping) {
                room = Some(bytes);
                return Poll::Pending;
            }
            self.shared.next(bytes, is_locked).map_or(Poll::Pending, Poll::Ready)
        })
        .await
    }

    /// Ready when nothing goes on, and what a reader changed is in its file. Whoever closes the app waits for it.
    pub async fn rests(&self) {
        poll_fn(|cx| {
            self.rests.register(cx.waker());
            let state = self.state();
            if state.is_wanted() || state.is_keeping { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
    }

    /// The worker has something else to do, or nothing.
    fn wake(&self) {
        self.worker.wake();
        self.app.wake();
        self.rests.wake();
    }
}

impl State {
    fn change(&mut self) {
        self.number = self.number.wrapping_add(1);
    }

    /// The app gets this in the place of what it waits for.
    fn refuse(&mut self, refusal: Refusal) {
        if !matches!(self.mail, Mail::Nothing | Mail::Done(_) | Mail::Answer(_) | Mail::Came(..)) {
            self.mail = Mail::Done(Err(refusal));
        }
    }

    /// Ends what a key began.
    fn end(&mut self, refusal: Refusal) {
        if let Some(begun) = self.begun.take() {
            self.is_keeping |= begun.is_ready && matches!(begun.does, Does::IsFile(_));
        }
        self.refuse(refusal);
        self.change();
    }

    fn is_wanted(&self) -> bool {
        let is_let = !self.is_locked && self.taken.is_none();
        matches!(self.mail, Mail::Save(_)) || is_let && (self.begun.is_some() || self.listens.is_some())
    }
}

/// For the app.
impl Desk {
    pub(crate) fn check(&self, nature: Nature) -> Result<(), Refusal> {
        let state = self.state();
        if state.is_locked {
            return Err(Refusal::NotAllowed(Ban::Locked));
        }
        if nature.needs_key() && state.keys == 0 && !state.keeps {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        state.taken.map_or(Ok(()), |by| Err(Refusal::InUse(by)))
    }

    pub(crate) fn listen(&self, what: Listens) -> Result<(), Refusal> {
        self.check(Nature::Listens)?;
        let mut state = self.state();
        (state.listens, state.is_fresh) = (Some(what), true);
        // Something that sends goes on first.
        if state.begun.is_none() {
            state.change();
            self.shared.set_side(Side::Nothing);
        }
        drop(state);
        self.wake();
        Ok(())
    }

    /// Something with this side that needs nothing to be ready.
    pub(crate) fn begin(&self, does: Does, side: Side) -> Result<(), Refusal> {
        self.check(Nature::Sends)?;
        self.start(Begun { does, is_ready: true }, side);
        Ok(())
    }

    /// Something that is only there once the worker has it ready.
    pub(crate) async fn begin_slowly(&self, does: Does, mail: Mail) -> Result<(), Refusal> {
        self.check(Nature::Sends)?;
        let side = if let Does::IsProgram { .. } = does { Side::Program(Answer::Nobody) } else { Side::Nothing };
        self.start(Begun { does, is_ready: false }, side);
        done(self.ask(mail).await)
    }

    fn start(&self, begun: Begun, side: Side) {
        let mut state = self.state();
        state.end(Refusal::NotAllowed(Ban::Key));
        // What listens starts from the beginning after it: a card that is there then is a new one.
        (state.begun, state.is_fresh) = (Some(begun), true);
        drop(state);
        self.shared.set_side(side);
        self.wake();
    }

    pub(crate) fn keep_sending(&self) -> Result<(), Refusal> {
        self.check(Nature::Sends)?;
        self.state().keeps = true;
        Ok(())
    }

    pub(crate) fn does(&self, which: impl FnOnce(&Does) -> bool) -> Result<(), Refusal> {
        let state = self.state();
        let is_it = state.begun.as_ref().is_some_and(|begun| begun.is_ready && which(&begun.does));
        if is_it { Ok(()) } else { Err(Refusal::NotAllowed(Ban::Key)) }
    }

    pub(crate) fn is_begun(&self) -> bool {
        self.state().begun.is_some()
    }

    /// All of it ends, and the app hears nothing more.
    pub(crate) fn stop(&self) {
        let mut state = self.state();
        (state.listens, state.keeps) = (None, false);
        state.end(Refusal::NotAllowed(Ban::Key));
        drop(state);
        self.shared.set_side(Side::Nothing);
        self.wake();
    }

    fn put(&self, mail: Mail) {
        let mut state = self.state();
        if let Mail::Save(_) = mail {
            state.change();
        }
        state.mail = mail;
        drop(state);
        self.worker.wake();
    }

    /// Puts this on the desk and waits for the answer. Nobody answers it any more once this is dropped.
    pub(crate) async fn ask(&self, mail: Mail) -> Mail {
        struct Asked<'d>(&'d Desk);

        impl Drop for Asked<'_> {
            fn drop(&mut self) {
                self.0.state().mail = Mail::Nothing;
            }
        }

        self.put(mail);
        let _asked = Asked(self);
        poll_fn(|cx| {
            self.app.register(cx.waker());
            let mut state = self.state();
            match state.mail {
                Mail::Done(_) | Mail::Answer(_) | Mail::Came(..) => {
                    Poll::Ready(mem::replace(&mut state.mail, Mail::Nothing))
                }
                _ => Poll::Pending,
            }
        })
        .await
    }
}

pub(crate) fn done(mail: Mail) -> Result<(), Refusal> {
    if let Mail::Done(result) = mail { result } else { Err(Refusal::Broken) }
}

/// For the worker.
impl Desk {
    /// The next job with its number, when there is one.
    pub(crate) fn job(&self) -> Option<(u32, Job)> {
        let mut state = self.state();
        if !state.is_wanted() {
            return None;
        }
        let job = if let Mail::Save(name) = &state.mail {
            let job = Job::Save(name.clone());
            state.mail = Mail::Taken;
            job
        } else if let Some(begun) = &state.begun {
            Job::Do(begun.does.clone())
        } else {
            Job::Listen(state.listens?, mem::take(&mut state.is_fresh))
        };
        Some((state.number, job))
    }

    /// Whether the next job is one for the radio. None is that there is no job.
    pub(crate) fn needs_radio(&self) -> Option<bool> {
        let state = self.state();
        state.is_wanted().then(|| !matches!(state.mail, Mail::Save(_)))
    }

    pub(crate) fn poll_job(&self, cx: &mut Context<'_>) -> Poll<()> {
        self.worker.register(cx.waker());
        if self.state().is_wanted() { Poll::Ready(()) } else { Poll::Pending }
    }

    /// Ready when the job with this number is not to be done any more.
    pub(crate) fn changed(&self, number: u32) -> impl Future<Output = ()> {
        poll_fn(move |cx| {
            self.worker.register(cx.waker());
            if self.state().number == number { Poll::Pending } else { Poll::Ready(()) }
        })
    }

    /// Takes what the app wants of the job that goes on.
    pub(crate) fn poll_mail(&self, cx: &mut Context<'_>) -> Poll<Mail> {
        self.worker.register(cx.waker());
        let mut state = self.state();
        match state.mail {
            Mail::BeginNtag(..) | Mail::Exchange { .. } | Mail::Say(_) | Mail::TurnOff(_) => {
                Poll::Ready(mem::replace(&mut state.mail, Mail::Taken))
            }
            _ => Poll::Pending,
        }
    }

    pub(crate) fn reply(&self, mail: Mail) {
        let mut state = self.state();
        if let Mail::Taken | Mail::Begin = state.mail {
            state.mail = mail;
        }
        drop(state);
        self.app.wake();
    }

    /// What began is ready.
    pub(crate) fn ready(&self) {
        if let Some(begun) = &mut self.state().begun {
            begun.is_ready = true;
        }
        self.reply(Mail::Done(Ok(())));
    }

    /// A job is over by itself. Nothing comes of one that is not to be done any more.
    pub(crate) fn finish(&self, number: u32, outcome: Outcome) {
        if self.state().number != number {
            return;
        }
        match outcome {
            Outcome::Lost(refusal) => return self.lose(refusal),
            Outcome::Refused(refusal) => self.state().end(refusal),
            Outcome::Ended(ending) => {
                self.state().end(Refusal::NotAllowed(Ban::Key));
                self.shared.end(End::Ended(ending));
            }
        }
        self.wake();
    }

    /// The file has what a reader changed, or never will. Then the app hears why.
    pub(crate) fn kept(&self, result: Result<(), Refusal>) {
        self.state().is_keeping = false;
        if let Err(refusal) = result {
            self.shared.spoil(Ending::Refused(refusal));
        }
        self.shared.wake();
        self.rests.wake();
    }
}
