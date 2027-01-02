// SPDX-License-Identifier: GPL-3.0-only

//! What whoever does the works and whoever loads the code take from the shell, and give back to it.

use oxiflipper_design::{Key, Touch};
use oxiflipper_protocol::oxi::ProblemCode;

use super::{Does, Says, Shell};
use crate::{
    app::{App, Change},
    guards::SETTLE,
    guests::Yes,
    loading::{Loading, without_code},
    memory::{Memory, PartId},
    system::{Registry, WithSystem},
    ticket::Ticket,
    work::{By, Ending, Order, Place},
};

/// How long after the key went down what it was to do still counts, once the finger is gone, in milliseconds. After that
/// the person may have put the device down, so they press again. A program has as long to ask again for what came.
const COUNTS_FOR: u32 = 1000;

/// A key opened something whose code is on its way.
#[derive(Clone, Copy)]
pub(super) struct Awaited {
    by: By,
    /// Nothing of it is left once Back went down, or something covered the screen, or the code did not come.
    does: Does,
    /// It was a yes to this part, which did not come. The next OK there says it again, and nothing else does.
    was_yes: Option<PartId>,
    key: Key,
    /// When it went down.
    since: u32,
    is_held: bool,
}

impl Awaited {
    /// What a finger holds down counts for as long as it does.
    fn counts(&self, now: u32) -> bool {
        self.is_held || now.wrapping_sub(self.since) <= COUNTS_FOR
    }

    /// It does not come, so nothing begins by itself, not even with another card.
    fn without_code(self, part: PartId) -> Self {
        Self { was_yes: self.was_yes.or(self.does.commits.then_some(part)), does: Does::default(), ..self }
    }
}

/// What a program asked for and has to wait for.
pub(super) struct AskedFor {
    /// The person said yes to it already, and it has this number.
    yes: Option<(u32, Yes)>,
    how: Waited,
}

/// How it is with what a program asked for, when its code was not there: see [`Shell::waited`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Waited {
    Still,
    /// Now is the moment to ask for the same again. It is kept for a second.
    There,
    /// It does not come, or something else came first, such as Back.
    Not(ProblemCode),
}

impl<A: App> Shell<A> {
    /// What waits for code from the card, the state "opening", or what did not get it. Whoever loads it says how that went
    /// with [`Shell::arrived`].
    pub fn loading(&self) -> Option<&Loading> {
        self.app.loading()
    }

    pub(super) fn is_opening(&self) -> bool {
        self.app.loading().is_some_and(Loading::waits)
    }

    /// Whether a program let something open that is not there yet.
    pub(super) fn opens_for_program(&self) -> bool {
        self.is_opening() && self.awaited.is_some_and(|awaited| awaited.by == By::Agent)
    }

    /// The code that something waits for is there, or does not come and why. What was asked for goes on from there. A key
    /// that sends still does while it is down. When it is up by then it does so once, as a short press does, but only
    /// within a second, and when nobody pressed Back and nothing covered the screen meanwhile. After that the screen opens
    /// and waits for a key. One that changes something does so whenever the code is there.
    ///
    /// Apart, because what waited is a kilobyte, and whoever has the shell would have it under all that it does.
    #[inline(never)]
    pub fn arrived(&mut self, how: Result<(), ProblemCode>) {
        if !self.is_opening() {
            return;
        }
        if self.app.loading().is_some_and(Loading::is_asked)
            && let Some(asked) = &mut self.asked_for
        {
            asked.how = how.map_or_else(|why| Waited::Not(without_code(why)), |()| Waited::There);
        }
        let before = self.before();
        let awaited = self.awaited.take();
        let counts = awaited.is_some_and(|awaited| awaited.counts(self.now));
        let is_let = counts && awaited.is_some_and(|awaited| awaited.does.sends);
        let change = self.with(|app, device| app.arrived(how, is_let, device));
        self.is_stale = true;
        if self.is_opening() {
            // It waits for one more, or for the program.
            self.awaited = awaited;
        } else if let Some(part) = self.app.loading().map(|loading| loading.part) {
            self.awaited = awaited.map(|awaited| awaited.without_code(part));
        }
        let by = awaited.map_or(By::Person, |awaited| awaited.by);
        self.asked(by, &before, change);
        if self.is_covered() {
            self.is_unseen |= change.is_new();
            if self.area_says().is_at_work() {
                self.with(A::stop);
            }
            return;
        }
        if self.guests.is_on() {
            return self.go_on_behind(change);
        }
        // A yes to what changes something is no less of one because the card is slow.
        let does = awaited.map_or(Does::default(), |Awaited { does, .. }| Does { sends: does.sends && counts, ..does });
        self.follow_touch(change, does.sends);
        if does.sends || does.commits {
            if let Some(awaited) = awaited {
                self.sends_with_arrows = !matches!(awaited.key, Key::Ok | Key::Back);
            }
            let is_command = does.sends && (change == Change::Sent || self.screen_says() == Says::SendingWhileHeld);
            self.begin(does, is_command, change == Change::Returned, by);
        }
        self.end_what_nobody_may_begin();
        if let Some(awaited) = awaited.filter(|_| by == By::Person && change.is_new() && !does.sends) {
            self.keep_from_a_second_tap(awaited.key, SETTLE);
        }
    }

    /// A touch may have asked for code that is not there yet. `was_opening` is whether something waited before it, which
    /// it gives nothing.
    pub(super) fn awaits(&mut self, by: By, does: Does, touch: Touch, was_opening: bool) {
        // Enter on a computer is an OK.
        let key = touch.key().unwrap_or(Key::Ok);
        let Some(loading) = self.app.loading() else { return self.awaited = None };
        let (part, waits) = (loading.part, loading.waits());
        if was_opening && self.awaited.is_some() && waits {
            return;
        }
        let was_yes = self.awaited.and_then(|awaited| awaited.was_yes).filter(|of| *of == part && key != Key::Back);
        let (is_held, since) = if by == By::Person { self.fingers.began(key) } else { (false, self.now) };
        let mut does = if was_opening { Does::default() } else { does };
        does.commits |= was_yes.is_some() && key == Key::Ok;
        let awaited = Awaited { by, does, was_yes, key, since, is_held };
        self.awaited = Some(if waits { awaited } else { awaited.without_code(part) });
    }

    /// A finger is gone. What it held counts a little longer.
    pub(super) fn lets_go_of_what_opens(&mut self) {
        if let Some(awaited) = &mut self.awaited {
            awaited.is_held &= self.fingers.began(awaited.key).0;
        }
    }

    /// Something covers the screen. What opens goes on behind it, and does nothing by itself any more.
    pub(super) fn takes_leave_from_what_opens(&mut self) {
        if let Some(awaited) = &mut self.awaited {
            (awaited.does, awaited.was_yes) = (Does::default(), None);
        }
    }

    /// Back goes down. It says whether there was anything on its way, which is over.
    pub(super) fn stop_opening(&mut self) -> bool {
        let is_on = self.is_opening() && !self.is_covered() && !self.guests.is_on();
        if is_on {
            self.gives_up(ProblemCode::StoppedByPerson);
        }
        is_on
    }

    /// Ends what is on its way, as Back does. When a program asked for it, that hears why.
    pub(super) fn gives_up(&mut self, why: ProblemCode) {
        if let Some(asked) = self.asked_for.as_mut().filter(|asked| !matches!(asked.how, Waited::Not(_))) {
            *asked = AskedFor { yes: None, how: Waited::Not(why) };
        }
        self.awaited = None;
        let change = self.with(A::stop);
        self.is_stale = true;
        if self.is_covered() {
            self.is_unseen |= change.is_new();
        } else {
            self.follow(change);
        }
    }

    /// The person presses a key on the picture that is still there. That comes first, and the program asks again.
    pub(super) fn comes_before_program(&mut self) {
        let is_unseen =
            self.app.loading().is_some_and(|loading| loading.is_asked() && loading.silent_for(self.now).is_some());
        if is_unseen && !self.is_covered() {
            self.gives_up(ProblemCode::Busy);
        }
    }

    /// Nobody asked again for what came.
    pub(super) fn forget_what_came(&mut self) {
        if self.gives_up_in() == Some(0) {
            self.gives_up(ProblemCode::NotAnswered);
        }
    }

    /// When that has something to do, in milliseconds.
    pub(super) fn gives_up_in(&self) -> Option<u32> {
        self.asked_for.as_ref().filter(|asked| asked.how == Waited::There)?;
        let loading = self.app.loading().filter(|loading| loading.is_asked())?;
        Some(COUNTS_FOR.saturating_sub(self.now.wrapping_sub(loading.since)))
    }

    /// How it is with what a program asked for with [`Shell::ask`] or [`Shell::open`], when that was
    /// [`ProblemCode::Busy`] because its code comes from the card first. Whoever has the request keeps it meanwhile, and
    /// asks for the same again once this is [`Waited::There`]. The yes that went with it is kept here, for a request with
    /// the same number. Nothing means that it did not wait for that, and was refused.
    pub fn waited(&mut self) -> Option<Waited> {
        let how = self.asked_for.as_ref()?.how;
        if let Waited::Not(_) = how {
            self.asked_for = None;
        }
        Some(how)
    }

    /// What a program asked for did not begin, and why. It may be that its code is on its way.
    pub(super) fn waits_for_program(&mut self, code: ProblemCode, yes: Option<(u32, Yes)>) {
        self.is_stale = true;
        self.asked_for = None;
        self.awaited = None;
        if code == ProblemCode::Busy && self.app.loading().is_some_and(Loading::is_asked) {
            self.asked_for = Some(AskedFor { yes, how: Waited::Still });
            self.awaited = Some(Awaited {
                by: By::Agent,
                does: Does::default(),
                was_yes: None,
                key: Key::Ok,
                since: self.now,
                is_held: false,
            });
            self.acts();
        }
    }

    /// The yes for what a program asks for, also when it gave that the time before.
    pub(super) fn yes_of(&mut self, number: u32, yes: Option<Yes>) -> Option<Yes> {
        yes.or_else(|| self.asked_for.as_mut()?.yes.take_if(|(of, _)| *of == number).map(|(_, yes)| yes))
    }

    /// It could not even begin, so the yes is for the next time.
    pub(super) fn keep_yes(&mut self, yes: Option<(u32, Yes)>) {
        if let Some(asked) = &mut self.asked_for {
            asked.yes = yes;
        }
    }
}

impl<A: App> Shell<A> {
    /// The same order, with the work itself in the place of its [`Ticket`]. When there is none, the job is over like this:
    /// its screen is gone already, or there is no memory for it.
    pub fn whole<R: Registry, M: Memory>(&mut self, order: Order<Ticket>) -> Result<Order<M::Work<R>>, Ending>
    where
        A: WithSystem<R, M>,
    {
        let work = self.app.system_mut().work_of(&order)?;
        let Order { number, by, permit, place, beside, .. } = order;
        Ok(Order { number, work, by, permit, place, beside })
    }

    /// See [`System::lend`](crate::System::lend).
    pub fn lend<R: Registry, M: Memory>(&mut self, place: Place) -> Option<M::Held<R>>
    where
        A: WithSystem<R, M>,
    {
        self.app.system_mut().lend(place)
    }

    /// See [`System::give_back`](crate::System::give_back). What opens may have waited for that: an area cannot make room
    /// before.
    pub fn give_back<R: Registry, M: Memory>(&mut self, place: Place, held: M::Held<R>)
    where
        A: WithSystem<R, M>,
    {
        let system = self.app.system_mut();
        system.give_back(place, held);
        if system.waits_for_held() {
            self.arrived(Ok(()));
        }
    }
}
