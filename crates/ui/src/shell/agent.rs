// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program does through the shell. It goes the same way as a key: the picture says what OK does, and a
//! work begins with a permit. What is only for fingers stays out, such as waiting for a long name to go by.
//!
//! Whether the program is paired is for the link to know. A person always comes first: nothing here happens while a key
//! is down, on a locked device, or in the place of an answer that only the person can give.

use oxiflipper_design::{Key, Signal, Takes, Touch};
use oxiflipper_protocol::oxi::{Effect, JobFound, ProblemCode, Request, ScreenSays};

use super::{Digest, Does, Pending, Shell};
use crate::{
    app::{App, Change, Says},
    look::{Finder, Look, Reader, Way},
    work::{By, Order, Work as _},
};

impl<A: App> Shell<A> {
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
        match self.app.nature().says {
            Says::Nothing | Says::Signal(Signal::Done | Signal::Failed | Signal::Attention) => ScreenSays::Nothing,
            Says::Signal(Signal::Working) => match self.app.work().map(|work| work.effect()) {
                Some(Effect::Listens) => ScreenSays::Listening,
                _ => ScreenSays::Working,
            },
            Says::Signal(Signal::Sending) | Says::SendingWhileHeld => ScreenSays::Sending,
            Says::Critical => ScreenSays::Critical,
            Says::Asking => ScreenSays::Asking,
        }
    }

    /// Does what OK does on a row of the screen that was read, held where it has to be.
    pub fn choose(&mut self, revision: u32, node: u32) -> Result<(), ProblemCode> {
        self.admit(revision)?;
        let mut before = None;
        loop {
            let mut finder = Finder { node, way: None };
            self.see(&mut finder);
            match finder.way.ok_or(ProblemCode::NotFound)? {
                Way::Press(Key::Ok) => return self.press_ok(true),
                Way::Press(key) => return self.press_as_program(Touch::Press(key)),
                Way::Ok => return self.press_ok(true),
                // The selection did not get closer, so this list does not go that way.
                Way::Step { left, .. } if before.is_some_and(|before| left >= before) => {
                    return Err(ProblemCode::Invalid);
                }
                // Going through a list only selects, so nobody has to look at the picture of each row.
                Way::Step { key, left } => {
                    before = Some(left);
                    self.act_as_program(Touch::Press(key), Does::default());
                }
            }
        }
    }

    /// Presses a key of the screen that was read, or of any with revision 0. The key is the one that the screen means:
    /// Up goes up, however the device is held.
    pub fn press_key(&mut self, revision: u32, key: Key, is_held: bool) -> Result<(), ProblemCode> {
        self.admit(revision)?;
        match key {
            Key::Ok => self.press_ok(is_held),
            Key::Back if is_held => self.press_as_program(Touch::Hold(key)),
            _ => self.press_as_program(Touch::Press(key)),
        }
    }

    /// Does what a program asks for by the name of the operation, and gives the work for it, which is to begin at once. The
    /// screen that shows it opens over the one that is there. `number` is the one that the link gave the job.
    pub fn ask(&mut self, number: u32, request: &Request<'_>) -> Result<Order<A::Work>, ProblemCode> {
        let effect = request.operation().ok_or(ProblemCode::Unsupported)?.effect();
        self.begin_for_program(effect, |app, settings, now| app.ask(request, settings, now))?;
        // It is what was asked for, and nothing stronger.
        let work = self.app.work().filter(|work| work.effect() <= effect);
        debug_assert!(work.is_some(), "its screen does not do what it was asked for");
        let work = work.ok_or(ProblemCode::Failed)?;
        Ok(self.give(number, Pending { work, by: By::Agent, is_command: false, is_asked_for: false }))
    }

    /// Opens a screen by its name, or the one for a file, without going through the menus. Nothing is sent by it. What it
    /// wants to read or to listen to comes from [`Shell::order`].
    pub fn open(&mut self, name: &str, file: Option<&str>) -> Result<(), ProblemCode> {
        self.begin_for_program(Effect::Listens, |app, settings, now| app.open(name, file, settings, now))
    }

    /// What the last work gave.
    pub fn found(&self) -> JobFound<'_> {
        self.app.found()
    }

    fn begin_for_program(
        &mut self,
        effect: Effect,
        begin: impl FnOnce(&mut A, &mut super::Settings, u32) -> Result<Change, ProblemCode>,
    ) -> Result<(), ProblemCode> {
        self.admit(0)?;
        if self.is_covered() || self.app.nature().goes_on() {
            return Err(ProblemCode::Busy);
        }
        let before = self.before();
        let change = begin(&mut self.app, &mut self.settings, self.now)?;
        self.acts();
        self.asked(By::Agent, &before, change);
        self.follow_touch(change, effect >= Effect::Sends);
        self.pending = None;
        self.settle();
        Ok(())
    }

    /// Whether a program may do something now, to the screen that it read.
    fn admit(&mut self, revision: u32) -> Result<(), ProblemCode> {
        if self.refused.is_some() {
            return Err(ProblemCode::StoppedByPerson);
        }
        if self.is_locked() {
            return Err(ProblemCode::Locked);
        }
        let says = self.app.nature().says;
        if self.scene.is_some() || self.fingers.is_any_down() || says == Says::Critical {
            return Err(ProblemCode::Busy);
        }
        if says == Says::Asking && !self.is_covered() {
            return Err(ProblemCode::Refused);
        }
        if revision != 0 && revision != self.revision() {
            return Err(ProblemCode::Changed);
        }
        Ok(())
    }

    fn press_ok(&mut self, may_hold: bool) -> Result<(), ProblemCode> {
        match self.draw_for(By::Agent).takes().ok_or(ProblemCode::Invalid)? {
            Takes::Hold if !may_hold => Err(ProblemCode::Invalid),
            Takes::Press => self.press_as_program(Touch::Press(Key::Ok)),
            Takes::Hold | Takes::Down => {
                self.press_as_program(Touch::Hold(Key::Ok))?;
                // The key comes up at once. What it began goes out whole, as for a short tap.
                let pending = self.pending.take();
                self.act(Touch::Release(Key::Ok), Does::default(), By::Agent);
                self.end_with_the_key();
                self.pending = pending;
                Ok(())
            }
        }
    }

    fn press_as_program(&mut self, touch: Touch) -> Result<(), ProblemCode> {
        let shown = self.draw_for(By::Agent);
        let does = Does::of(&shown, touch);
        let is_ok = matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok));
        if shown.is_too_soon(touch) || is_ok && !does.is_ok {
            return Err(ProblemCode::Invalid);
        }
        self.act_as_program(touch, does);
        Ok(())
    }

    fn act_as_program(&mut self, touch: Touch, does: Does) {
        self.sent = None;
        self.acts();
        self.act(touch, does, By::Agent);
        // Nothing that the person was about to press was for this.
        self.settle();
        self.fingers.forget();
    }

    fn acts(&mut self) {
        (self.acted, self.lit, self.is_stale) = (Some(self.now), Some(self.now), true);
    }
}
