// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program does through the shell. It goes the same way as a key: the picture says what OK does, and a
//! work begins with a permit. What is only for fingers stays out, such as waiting for a long name to go by.
//!
//! Whether the program is paired is for the link to know. A person always comes first: nothing here happens while a key
//! is down, or in the place of an answer that only the person can give. On a locked device a program sees the lock and
//! touches nothing, and what it asks for by name goes on there where the person let it.

use oxiflipper_design::{Content, Key, Keyboard, Signal, Takes, Touch, View};
use oxiflipper_protocol::{
    KeptDetail, Written,
    oxi::{Effect, JobFound, Operation, ProblemCode, Reply, Request, ScreenSays},
};

use super::{Digest, Does, Pending, Shell};
use crate::{
    app::{App, Change, Device, Says},
    guests::Yes,
    look::{Finder, Look, Reader, Way},
    shown::{Eye, Seen},
    work::{By, Order, Place, Program, Work as _},
};

/// The keyboard that is on the screen.
struct Keys(Option<Keyboard>);

impl Eye for Keys {
    fn see(&mut self, _: &'static str, _: &'static str, seen: Seen<'_>) {
        if let Seen::View(View { content: Content::Keyboard { keyboard, .. }, .. }) = seen {
            self.0 = Some((*keyboard).clone());
        }
    }
}

/// How a program presses OK.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Short,
    Held,
    /// It is held where the picture says that it has to be. Where OK has two uses, this is the first.
    AsItTakes,
}

impl<A: App> Shell<A> {
    /// Whose the next thing is that the shell is asked for here. Whoever has the link says it before each one, and what
    /// that begins has the name in its [`Permit`](crate::Permit).
    pub fn acts_for(&mut self, program: &str) {
        self.program = Program::of(program);
    }

    /// The screen as data, with the rows from this one on.
    pub fn look(&mut self, first: usize) -> Look {
        let mut look = Look::new(self.revision(), self.says(), self.is_locked());
        self.see(&mut Reader { look: &mut look, first });
        look
    }

    /// The number of what the screen says. It is another one, and higher, when that is something else. It is only
    /// worked out when somebody asks.
    pub fn revision(&mut self) -> u32 {
        let said = self.digest();
        if self.said != Some(said) {
            // 0 is for any screen.
            (self.said, self.revision) = (Some(said), self.revision.wrapping_add(1).max(1));
        }
        self.revision
    }

    fn digest(&self) -> u32 {
        let mut digest = Digest::new();
        digest.add(&[self.says() as u8, u8::from(self.is_locked()), u8::from(self.scene.is_some())]);
        self.see(&mut digest);
        digest.sum()
    }

    fn says(&self) -> ScreenSays {
        if self.is_covered() {
            return ScreenSays::Nothing;
        }
        match self.screen_says() {
            Says::Signal(Signal::Working | Signal::Waiting) => match self.app.work().map(|work| work.effect()) {
                Some(Effect::Listens) => ScreenSays::Listening,
                _ => ScreenSays::Working,
            },
            Says::Signal(Signal::Sending) | Says::SendingWhileHeld => ScreenSays::Sending,
            Says::Critical => ScreenSays::Critical,
            Says::Asking => ScreenSays::Asking,
            // Nothing goes on, or it is over already.
            Says::Nothing | Says::Signal(_) => ScreenSays::Nothing,
        }
    }

    /// Does what OK does on a row of the screen that was read, held where it has to be. One that is not read yet is only
    /// gone to, so that it comes.
    pub fn choose(&mut self, revision: u32, node: u32) -> Result<(), ProblemCode> {
        self.admit(revision)?;
        let mut before = None;
        loop {
            let mut finder = Finder { node, way: None };
            self.see(&mut finder);
            match finder.way.ok_or(ProblemCode::NotFound)? {
                Way::Press(Key::Ok) | Way::Ok => return self.press_ok(Press::AsItTakes),
                Way::Press(key) => return self.press_arrow(key, false),
                Way::Coming => return Ok(()),
                // The selection did not get closer, so this list does not go that way.
                Way::Step { left, .. } if before.is_some_and(|before| left >= before) => {
                    return Err(ProblemCode::Invalid);
                }
                // Going through a list only selects, so nobody has to look at the picture of each row.
                Way::Step { key, left } => {
                    if self.is_only_for_person(Touch::Press(key)) {
                        return Err(ProblemCode::Refused);
                    }
                    before = Some(left);
                    self.act_as_program(Touch::Press(key), Does::default());
                }
            }
        }
    }

    /// Presses a key of the screen that was read, or of any with revision 0. The key is the one that the screen means:
    /// Up goes up, however the device is held. On a question Back is a no, and the only answer that a program has.
    pub fn press_key(&mut self, revision: u32, key: Key, is_held: bool) -> Result<(), ProblemCode> {
        if key == Key::Back && !is_held && self.is_asking() {
            self.admit_to(revision, Self::check_no)?;
        } else {
            self.admit(revision)?;
        }
        match key {
            Key::Ok => self.press_ok(if is_held { Press::Held } else { Press::Short }),
            Key::Back if is_held => self.press_as_program(Touch::Hold(key)),
            Key::Back => self.press_as_program(Touch::Press(key)),
            _ => self.press_arrow(key, is_held),
        }
    }

    /// Types this on the keyboard of the screen that was read, or of any with revision 0, all of it or nothing. With
    /// `is_instead` what is there before the cursor goes first. It never saves: OK is on that after it.
    pub fn type_text(&mut self, revision: u32, text: &str, is_instead: bool) -> Result<(), ProblemCode> {
        self.admit(revision)?;
        if self.is_only_for_person(Touch::ERASE) {
            return Err(ProblemCode::Refused);
        }
        let mut keys = Keys(None);
        self.see(&mut keys);
        let mut keyboard = keys.0.ok_or(ProblemCode::NotFound)?;
        if keyboard.is_secret() {
            return Err(ProblemCode::Refused);
        }
        let mut erased = 0;
        while is_instead && keyboard.type_letter('\u{8}', self.now) {
            erased += 1;
        }
        if !text.chars().all(|letter| !letter.is_control() && keyboard.type_letter(letter, self.now)) {
            return Err(ProblemCode::Invalid);
        }
        let touches = core::iter::repeat_n(Touch::ERASE, erased).chain(text.chars().map(Touch::Letter));
        touches.for_each(|touch| self.act_as_program(touch, Does::default()));
        // It takes nothing while it saves what it had.
        let mut now = Keys(None);
        self.see(&mut now);
        if now.0.is_some_and(|now| now.text() == keyboard.text()) { Ok(()) } else { Err(ProblemCode::Busy) }
    }

    /// Does what a program asks for by the name of the operation, and gives the work for it, which is to begin at once. The
    /// screen that shows it opens over the one that is there. `number` is the one that the link gave the job.
    ///
    /// What [`Operation::needs_yes`](oxiflipper_protocol::oxi::Operation::needs_yes) is only done with the yes that the
    /// person gave to [`Shell::come_for`], and nothing here does it without one.
    ///
    /// When its code comes from the card first, it is [`ProblemCode::Busy`], and [`Shell::waited`] says when to ask again,
    /// with the same number.
    ///
    /// It may take more than one work. The others come from [`Shell::order`], and [`Shell::is_unfinished`] says when it is over.
    ///
    /// One that has no screen begins beside whatever is open, and [`Order::beside`] says so. [`Shell::found_by`] has what it
    /// found.
    pub fn ask(&mut self, number: u32, request: &Request<'_>, yes: Option<Yes>) -> Result<Order<A::Work>, ProblemCode> {
        let operation = request.operation().ok_or(ProblemCode::Unsupported)?;
        self.ask_for(number, operation, request, yes)
    }

    /// The same for who knows which operation it is, as the link does, and does not have to look for it in the request.
    pub fn ask_for(
        &mut self,
        number: u32,
        operation: Operation,
        request: &Request<'_>,
        yes: Option<Yes>,
    ) -> Result<Order<A::Work>, ProblemCode> {
        self.detail = KeptDetail::default();
        let yes = self.yes_of(number, yes);
        // A yes from before the lock was for a device that somebody had in their hand.
        if operation.needs_yes() && self.is_locked() {
            return Err(ProblemCode::Locked);
        }
        if operation.needs_yes() && yes.as_ref().and_then(|yes| yes.operation) != Some(operation) {
            return Err(ProblemCode::Refused);
        }
        self.check_by_name()?;
        let effect = operation.effect();
        if let Some(order) = self.ask_beside(number, request, effect) {
            return order;
        }
        let yes = yes.map(|yes| (number, yes));
        self.begin_for_program(effect, false, yes, &mut |app, device| app.ask(request, device))?;
        // It is what was asked for, and nothing stronger.
        let work = self.app.work().filter(|work| work.effect() <= effect);
        debug_assert!(work.is_some(), "its screen does not do what it was asked for");
        let work = work.ok_or(ProblemCode::Failed)?;
        self.rest = None;
        let order = self.give(number, Pending { work, by: By::Agent, is_command: false, is_asked_for: false });
        self.given.iter_mut().for_each(|given| (given.is_by_name, given.lets) = (true, effect));
        Ok(order)
    }

    /// Brings something to the job in front that a program asked for by name, such as the bytes of `serial.pass` to the
    /// port of `serial.open`, and gives the number of that job. It is on its way once whoever does the job has it from
    /// [`Shell::change`]. Nobody brings anything to what a person began.
    pub fn bring(&mut self, request: &Request<'_>) -> Result<u32, ProblemCode> {
        self.check_by_name()?;
        let asked = self.given.as_ref().filter(|given| given.is_by_name).map(|given| given.number);
        let number = asked.filter(|number| self.wants(*number)).ok_or(ProblemCode::NotFound)?;
        self.app.takes(request).ok_or(ProblemCode::NotFound)??;
        self.acts();
        Ok(number)
    }

    /// Opens a screen by its name, or the one for a file, without going through the menus. Nothing is sent by it. What it
    /// wants to read or to listen to comes from [`Shell::order`]. It may have to [wait](Shell::waited) for its code, too.
    pub fn open(&mut self, name: &str, file: Option<&str>) -> Result<(), ProblemCode> {
        let is_shut_out = self.is_locked();
        self.begin_for_program(Effect::Listens, is_shut_out, None, &mut |app, device| app.open(name, file, device))
    }

    /// Presses a button of the app that the program leads. It is the app that knows its buttons, and not the picture.
    pub fn press_in_app(&mut self, mut press: impl FnMut(&mut A) -> Change) -> Result<(), ProblemCode> {
        self.begin_for_program(Effect::Sends, self.is_locked(), None, &mut |app, _| Ok(press(app)))
    }

    /// Whether a program may open something now, or do something that opens a screen.
    pub fn may_begin(&mut self) -> Result<(), ProblemCode> {
        self.admit(0)?;
        if self.is_covered() || self.screen_says().goes_on() { Err(ProblemCode::Busy) } else { Ok(()) }
    }

    /// What a program opened last stays for as long as it wants, and what it opens next comes over it. This is where.
    pub fn keep(&mut self) -> Place {
        self.app.keep();
        self.app.place()
    }

    /// Whether that is still there. The person may have left it.
    pub fn is_open(&self, place: Place) -> bool {
        self.app.is_open(place)
    }

    /// The program is done with what it opened there, with [`Shell::open`] or [`Shell::ask`].
    pub fn close(&mut self, place: Place) {
        self.go_on_with(&mut |app, device| app.close_for_program(place, device));
    }

    /// What the last work gave.
    pub fn found(&self) -> Written<JobFound<'_>> {
        self.app.found()
    }

    /// Answers an operation that only reads what an area that is open knows, such as `login.read`. When none of them does,
    /// nothing goes on there, and the reply with nothing in it says that.
    pub fn answer(&self, request: &Request<'_>, give: &mut dyn FnMut(Written<Reply<'_>>)) -> bool {
        self.app.answer(request, self.now, give)
    }

    /// `is_shut_out` is whether the lock keeps it from this.
    pub(super) fn begin_for_program(
        &mut self,
        effect: Effect,
        is_shut_out: bool,
        yes: Option<(u32, Yes)>,
        begin: &mut dyn FnMut(&mut A, &mut Device<'_>) -> Result<Change, ProblemCode>,
    ) -> Result<(), ProblemCode> {
        let is_free = self.panel.is_none() && self.opening.is_none() && !self.screen_says().goes_on();
        if let Err(code) = self.check(is_shut_out).and(if is_free { Ok(()) } else { Err(ProblemCode::Busy) }) {
            self.keep_yes(yes);
            return Err(code);
        }
        let before = self.before();
        self.turns = None;
        let change = match self.with(begin) {
            Ok(change) => change,
            Err(code) => {
                self.waits_for_program(code, yes);
                return Err(code);
            }
        };
        (self.asked_for, self.awaited) = (None, None);
        if let Some((beside, is_on)) = self.turns.take() {
            self.turn(beside, is_on, Does { sends: effect >= Effect::Sends, ..Does::default() }, By::Agent);
        }
        // It comes again when the program is done.
        self.guests.step_aside();
        self.acts();
        self.asked(By::Agent, &before, change);
        self.without_a_sound(|shell| shell.follow_touch(change, effect >= Effect::Sends));
        self.pending = None;
        self.settle();
        Ok(())
    }

    /// Takes back what came by itself, as [`Shell::withdraw`] does, for a program that answers it: the alarm that rings.
    pub fn withdraw_for_program(&mut self, number: u32) -> Result<(), ProblemCode> {
        if self.refused.is_some() {
            return Err(ProblemCode::StoppedByPerson);
        }
        self.withdraw(number);
        self.acts();
        Ok(())
    }

    /// Turns the device off for a program. It ends nothing that goes on, and loses nothing that was not saved.
    pub fn turn_off_for_program(&mut self) -> Result<(), ProblemCode> {
        self.admit(0)?;
        if !self.has.turn_off {
            return Err(ProblemCode::Unsupported);
        }
        if self.area_says().goes_on() || self.app.is_unsaved() {
            return Err(ProblemCode::Busy);
        }
        self.acts();
        self.turn_off();
        Ok(())
    }

    /// Whether a program may do something now, to the screen that it read.
    pub(super) fn admit(&mut self, revision: u32) -> Result<(), ProblemCode> {
        self.admit_to(revision, |shell| shell.check(shell.is_locked()))
    }

    fn admit_to(
        &mut self,
        revision: u32,
        check: impl FnOnce(&Self) -> Result<(), ProblemCode>,
    ) -> Result<(), ProblemCode> {
        check(self)?;
        if revision != 0 && revision != self.revision() {
            return Err(ProblemCode::Changed);
        }
        Ok(())
    }

    /// Whether a program may ask for anything by its name now. This comes before whether there is room for it.
    fn check_by_name(&self) -> Result<(), ProblemCode> {
        if self.refused.is_some() {
            return Err(ProblemCode::StoppedByPerson);
        }
        if self.is_locked() && !self.lets_programs() { Err(ProblemCode::Locked) } else { Ok(()) }
    }

    /// `is_shut_out` is whether the lock keeps it from this.
    fn check(&self, is_shut_out: bool) -> Result<(), ProblemCode> {
        // An answer behind the lock waits for the person to open it.
        self.check_all_but_questions(is_shut_out || self.is_locked() && self.screen_says() == Says::Asking)?;
        if self.is_asking() { Err(ProblemCode::Refused) } else { Ok(()) }
    }

    /// The same, where a question on the screen is not in the way.
    fn check_no(&self) -> Result<(), ProblemCode> {
        self.check_all_but_questions(self.is_locked())
    }

    fn check_all_but_questions(&self, is_shut_out: bool) -> Result<(), ProblemCode> {
        if self.refused.is_some() {
            return Err(ProblemCode::StoppedByPerson);
        }
        if is_shut_out {
            return Err(ProblemCode::Locked);
        }
        let is_awaited = self.is_opening() && !self.opens_for_program();
        let is_critical = self.screen_says() == Says::Critical;
        let is_busy = self.scene.is_some() || self.lent.is_some() || self.fingers.is_any_down();
        if is_busy || is_critical || is_awaited {
            return Err(ProblemCode::Busy);
        }
        if self.is_ringing() { Err(ProblemCode::Refused) } else { Ok(()) }
    }

    /// Whether the person sees a question that only they can say yes to.
    fn is_asking(&self) -> bool {
        self.screen_says() == Says::Asking && !self.is_covered()
    }

    fn press_ok(&mut self, press: Press) -> Result<(), ProblemCode> {
        let shown = self.draw_for(By::Agent);
        match shown.takes().ok_or(ProblemCode::Invalid)? {
            Takes::Hold if press == Press::Short => Err(ProblemCode::Invalid),
            Takes::Press if press != Press::Held || shown.held().is_none() => {
                self.press_as_program(Touch::Press(Key::Ok))
            }
            _ => self.hold_as_program(Key::Ok),
        }
    }

    fn press_arrow(&mut self, key: Key, is_held: bool) -> Result<(), ProblemCode> {
        let shown = self.draw_for(By::Agent);
        let acts_while_down = shown.meaning(key).is_some_and(|meaning| meaning.takes == Takes::Down);
        if acts_while_down || is_held && shown.holds_arrows() {
            return self.hold_as_program(key);
        }
        self.press_as_program(Touch::Press(key))
    }

    /// The key comes up at once. What it began goes out whole, as for a short tap.
    fn hold_as_program(&mut self, key: Key) -> Result<(), ProblemCode> {
        self.press_as_program(Touch::Hold(key))?;
        let pending = self.pending.take();
        self.act(Touch::Release(key), Does::default(), By::Agent);
        self.end_with_the_key();
        self.pending = pending;
        Ok(())
    }

    fn press_as_program(&mut self, touch: Touch) -> Result<(), ProblemCode> {
        let shown = self.draw_for(By::Agent);
        let does = Does::of(&shown, touch);
        let is_ok = matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok));
        self.sends_with_arrows = !is_ok;
        if shown.is_too_soon(touch) || is_ok && !does.is_ok {
            return Err(ProblemCode::Invalid);
        }
        if self.is_only_for_person(touch) {
            return Err(ProblemCode::Refused);
        }
        self.act_as_program(touch, does);
        Ok(())
    }

    fn act_as_program(&mut self, touch: Touch, does: Does) {
        self.sent = None;
        self.acts();
        let before = self.only_of_person();
        self.act(touch, does, By::Agent);
        debug_assert!(before == self.only_of_person(), "only the person may change this: see `Nature`");
        // Nothing that the person was about to press was for this.
        self.settle();
        self.fingers.forget();
    }

    /// All settings that only the person changes, in short.
    fn only_of_person(&self) -> u32 {
        let mut digest = Digest::new();
        if cfg!(debug_assertions) {
            self.each_setting(&mut |_, setting| {
                if setting.is_only_for_person {
                    digest.add(setting.now.as_bytes());
                }
            });
        }
        digest.sum()
    }

    /// A program does something for the person. The picture says so for a moment, with the light on, and Back stops it.
    pub fn acts(&mut self) {
        (self.acted, self.used, self.is_stale) = (Some(self.now), self.now, true);
        // A device in a pocket stays dark.
        if !self.is_locked() {
            self.lit = Some(self.now);
        }
    }
}
