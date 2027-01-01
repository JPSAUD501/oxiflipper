// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself over the screens, and what a work that goes on asks of the person.

use oxiflipper_design::{Content, Cue, Key, Signal, Touch, View};
use oxiflipper_protocol::oxi::{Effect, Operation, ProblemCode};

use super::{Call, Does, Scene, Shell};
use crate::{
    app::{App, Change, Nature, Says},
    area::Spot,
    guests::{Arrival, Next, Rank, Reply},
    settings::ModsSend,
    shown::{Eye, Seen, Shown},
    work::{By, Permit, Work as _, is_same},
};

/// What the person says to a work that goes on and wants to send, erase or write something of its own, as a script does.
#[derive(PartialEq, Eq, Debug)]
#[must_use = "a yes that is lost is not given again"]
pub enum Lets {
    Yes(Permit),
    No,
    /// Nobody said anything yet. The work tells its screen what it wants, which asks the person, and waits here.
    NotYet,
}

/// The work that the person answered.
#[derive(Clone, Copy)]
pub(super) struct Answered {
    number: u32,
    /// A yes or a no to the last question, until the work asks for it.
    given: Option<bool>,
    /// It may send what comes next too, until it is over, the device locks or Back stops what it sends.
    may_go_on: bool,
    /// It got a yes, so what its screen says that it sends is what the person allowed.
    is_let: bool,
}

impl<A: App> Shell<A> {
    /// Lets a screen come by itself, and gives it a number. It comes over whatever is there as soon as it may, and what goes
    /// on there goes on, unless it sends: see [`Rank`]. [`Shell::reply`] has what the person said. When too many wait
    /// already it is [`ProblemCode::Busy`].
    pub fn come(&mut self, arrival: Arrival) -> Result<u32, ProblemCode> {
        let number = self.guests.add(arrival, self.now)?;
        if self.is_locked() {
            self.guests.lock();
        }
        Ok(number)
    }

    /// Asks the person for what a program wants and may not do without them: see [`Operation::needs_yes`]. The reply has the
    /// yes that [`Shell::ask`] takes.
    pub fn come_for(&mut self, operation: Operation, who: &str, about: &str) -> Result<u32, ProblemCode> {
        self.admit(0)?;
        let guest = self.app.question(operation).ok_or(ProblemCode::Unsupported)?;
        let arrival = Arrival::new(guest).from(who).and_then(|arrival| arrival.about(about));
        self.come(arrival.ok_or(ProblemCode::Invalid)?)
    }

    /// What the person said to one of those that are `wanted`, by their numbers. It gives each reply once.
    pub fn reply(&mut self, wanted: impl Fn(u32) -> bool) -> Option<(u32, Reply)> {
        self.guests.reply(wanted)
    }

    /// Whoever let it come does not wait any more: the cable is out, or the battery charges. A question that the person sees
    /// says so, so that nobody thinks that their yes came in time.
    pub fn withdraw(&mut self, number: u32) {
        self.catch_up();
        if self.guests.withdraw(number, self.now) {
            self.follow_guest(if self.guests.is_on() { Next::Says } else { Next::Leaves });
            self.settle();
        }
    }

    /// What the screen that is on is like, whoever it is of.
    pub(super) fn nature(&self) -> Nature {
        self.guests.nature().unwrap_or_else(|| self.app.nature())
    }

    /// What it says, which is all that most want to know of it. The rest is then on the stack in here alone.
    #[inline(never)]
    pub(super) fn screen_says(&self) -> Says {
        self.nature().says
    }

    /// The same of the area, whatever is over it.
    #[inline(never)]
    pub(super) fn area_says(&self) -> Says {
        self.app.nature().says
    }

    /// It is seen over the lock.
    pub(super) fn is_ringing(&self) -> bool {
        self.guests.rank() == Some(Rank::Alarm)
    }

    /// The next one comes when nothing is in its way, and those that are there end when their time is over.
    pub(super) fn receive(&mut self) {
        let is_down = self.fingers.keys.is_down();
        if self.guests.is_on() && !self.is_covered() {
            self.catch_up();
            let next = self.guests.tick(self.now, is_down);
            if !matches!(next, Next::Stay) {
                self.follow_guest(next);
                self.settle();
            }
        }
        if self.is_ringing() {
            // Neither the light nor the lock is late for who has to get up first.
            (self.used, self.lit) = (self.now, Some(self.now));
        }
        let is_lent = self.is_lent_in_front();
        let over_lent = self.guests.next_over_lent().filter(|_| is_lent);
        let Some((number, guest)) = over_lent.or_else(|| self.guests.next()) else { return };
        let (rank, nature) = (guest.rank(), self.app.nature());
        let is_met = guest.pairs() && nature.is_meeting && !is_lent;
        let is_busy = nature.says == Says::Critical || nature.is_sending() && !is_met || is_lent;
        let may_come = self.scene.is_none()
            && match rank {
                Rank::Alarm => nature.says != Says::Critical,
                _ if over_lent.is_some() => true,
                Rank::Notice | Rank::Question => {
                    !self.is_covered() && !is_down && !is_busy && nature.says != Says::Asking
                }
            }
            && (rank != Rank::Notice || (is_met || !self.is_acting() || over_lent.is_some()) && !nature.keeps_notices);
        if may_come {
            return self.let_in(number, is_met);
        }
        // Nothing may come over what is critical, and who sleeps has to hear it all the same.
        if rank == Rank::Alarm && self.scene.is_none() {
            if self.once.is_none() {
                self.say_once(Some(Signal::Alarm.pattern()));
            }
            return;
        }
        // Nothing on the display says so yet, so the light and the vibration do, once for each.
        if (self.is_locked() || is_busy) && number > self.called_for {
            self.called_for = number;
            let pattern = Some(Signal::Attention.pattern());
            if self.is_locked() {
                self.is_stale = true;
                self.call(Call::News, pattern);
            } else {
                self.say_once(pattern);
            }
        }
    }

    /// `is_met` is whether what goes on waits for just this.
    fn let_in(&mut self, number: u32, is_met: bool) {
        self.catch_up();
        self.panel = None;
        if !is_met {
            if self.area_says().is_sending() {
                let change = self.with(A::stop);
                self.follow(change);
            }
            (self.allowed, self.pending) = (None, None);
        }
        if self.app.has_mod() {
            // Its sound, its light and its game are for its own screen.
            self.with(A::end);
        }
        self.takes_leave_from_what_opens();
        self.guests.open(number, self.now);
        self.lit = Some(self.now);
        self.follow(Change::Opened);
        self.settle();
        self.fingers.forget();
        if !self.is_delayed {
            (self.is_delayed, self.used) = (true, self.now);
        }
    }

    /// A touch on it. It says whether another screen is there now.
    pub(super) fn touch_guest(&mut self, touch: Touch, does: Does, by: By) -> Change {
        let before = self.before();
        match self.guests.touch(touch, does.is_ok, self.now) {
            Next::Opens(spot) => match self.with(|app, device| app.go(&spot, device)) {
                Ok(change) => {
                    self.guests.opened();
                    self.awaits(by, does, touch, false);
                    self.asked(by, &before, change);
                    self.follow_touch(change, does.sends);
                    self.begin(does, false, false, by);
                    change
                }
                Err(code) => {
                    self.guests.not_opened(code, self.now);
                    self.follow_guest(Next::Says)
                }
            },
            next => self.follow_guest(next),
        }
    }

    fn follow_guest(&mut self, next: Next) -> Change {
        let change = match next {
            Next::Stay | Next::Opens(_) => Change::Stay,
            Next::Moved => Change::Moved,
            Next::Says => Change::Opened,
            Next::Asks => Change::Returned,
            // What came behind it meanwhile is news.
            Next::Leaves if core::mem::take(&mut self.has_news) => Change::Opened,
            Next::Leaves => Change::Returned,
        };
        if self.is_covered() {
            // It was over the lock, which has nothing to say of the screens behind it.
            (self.saying, self.is_stale, self.changed) = (None, true, self.now);
        } else if !self.goes_on_after_the_code() {
            self.follow(change);
        }
        change
    }

    /// Stops what goes on in the area that is on, also when something came over it.
    pub(super) fn stop_here(&mut self) {
        let change = self.with(A::stop);
        if self.guests.is_on() {
            self.has_news |= self.end_what_nobody_asks_for() || change != Change::Stay;
        } else {
            self.follow(change);
        }
    }

    /// What a work says goes to its screen, and the one that is over it stays.
    pub(super) fn go_on_behind(&mut self, change: Change) {
        if self.ends_the_code() {
            return;
        }
        self.has_news |= self.end_what_nobody_asks_for() || change.is_new();
        if self.area_says().is_sending() && !self.is_let() {
            self.with(A::stop);
        }
        // Nothing may come over this, and its screen says what not to do.
        if self.area_says() == Says::Critical {
            self.guests.step_aside();
            self.follow(Change::Opened);
            self.settle();
        }
    }

    /// Whether this work may send, erase or write what it wants now. Its screen asks the person when it hears of it, and
    /// says what they said with [`Around::lets`](crate::Around::lets). A yes is for one signal, or for all of this work when
    /// the person set it so. In any case it is over when the device locks, when Back stops what is sent, and with the work.
    pub fn lets(&mut self, number: u32, effect: Effect) -> Lets {
        if !self.wants(number) {
            return Lets::No;
        }
        let Some(answered) = self.answered.as_mut().filter(|answered| answered.number == number) else {
            return Lets::NotYet;
        };
        // What erases or writes is asked for each time.
        match answered.given.take().or((answered.may_go_on && effect == Effect::Sends).then_some(true)) {
            None => Lets::NotYet,
            Some(false) => Lets::No,
            Some(true) => {
                answered.is_let = true;
                Lets::Yes(Permit::new(By::Person, effect, &self.program))
            }
        }
    }

    /// Whether what goes on is a work that the person let send by itself, or whose one yes was for all of it.
    pub(super) fn is_let(&self) -> bool {
        let Some(given) = self.given.as_ref().filter(|given| given.is_wanted) else { return false };
        let is_it = || self.app.work().is_some_and(|now| is_same(&given.work, &now));
        self.answered.is_some_and(|answered| answered.is_let && answered.number == given.number)
            || given.work.has_one_yes() && is_it()
    }

    /// The person answered the work that is on, with a key whose picture said what it does.
    pub(super) fn answer_work(&mut self, is_yes: bool, does: Does, by: By) {
        let Some(number) = self.given.as_ref().map(|given| given.number) else { return };
        debug_assert!(!is_yes || does.commits || does.sends, "nothing on the picture says that this is a yes");
        let is_yes = is_yes && (does.commits || does.sends) && by == By::Person;
        let may_go_on = is_yes && does.sends && self.settings.mods.send == ModsSend::Once;
        self.answered = Some(Answered { number, given: Some(is_yes), may_go_on, is_let: false });
    }

    /// The screen has a question now, so an answer that the work did not take was to the one before.
    pub(super) fn forget_answer(&mut self) {
        if self.area_says() == Says::Asking
            && let Some(answered) = &mut self.answered
        {
            answered.given = None;
        }
    }

    #[inline(never)]
    pub(super) fn show_guest(&self, eye: &mut dyn Eye) {
        self.guests.show(
            &|give| self.each_setting(give),
            &mut Shown::to(eye, self.known()),
            self.settings.language,
            self.now,
        );
    }

    /// Turns it off, if it can. Nothing comes back from this.
    pub(super) fn turn_off(&mut self) {
        if self.has.turn_off {
            self.quiet();
            // Whatever has no screen is not of the one that was there, so only this ends it.
            self.take_sides_from_program();
            self.scene = Some((Scene::Off, self.now));
            self.cue(Cue::TurnsOff);
        }
    }

    /// A place of the device over what is there, for a row of the quick panel.
    pub(super) fn go_from_panel(&mut self, screen: &'static str, by: By) {
        let before = self.before();
        let spot = Spot::new(screen);
        match self.with(|app, device| app.go(&spot, device)) {
            Ok(change) => {
                // What came behind the panel is still there on the way back.
                self.is_unseen = false;
                self.uncover();
                self.awaits(by, Does::default(), Touch::Press(Key::Ok), false);
                self.asked(by, &before, change);
                self.follow(change);
            }
            Err(_) => self.is_full = true,
        }
    }

    /// Whether this touch is one that only the person may do right now.
    pub(super) fn is_only_for_person(&self, touch: Touch) -> bool {
        if self.is_covered() || !self.nature().is_only_for_person {
            return false;
        }
        match touch {
            Touch::Press(Key::Back) | Touch::Hold(Key::Back) => false,
            // On a question the row is the answer, and nobody else puts the finger of the person on the yes.
            Touch::Press(Key::Up | Key::Down) => {
                let mut asks = Asks(false);
                self.see(&mut asks);
                asks.0
            }
            _ => true,
        }
    }
}

/// Whether the screen is a question with answers to choose from.
struct Asks(bool);

impl Eye for Asks {
    fn see(&mut self, _: &'static str, _: &'static str, seen: Seen<'_>) {
        self.0 = matches!(seen, Seen::View(View { content: Content::Question(_), .. }));
    }
}
