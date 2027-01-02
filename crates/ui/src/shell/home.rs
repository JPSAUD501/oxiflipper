// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program does with what the person has at home, with the lock, and with the notices that wait. As in all
//! that a program does here, the person comes first.

use oxiflipper_packed::Letters;
use oxiflipper_protocol::oxi::{Effect, ProblemCode, ScreenSays};

use super::Shell;
use crate::{
    app::{App, Says},
    area::Spot,
    arrows::AtHome,
    favorites::Favorites,
    look::Look,
    shown::Shown,
    words::Voice,
};

impl<A: App> Shell<A> {
    /// Changes the favorites, the menu, the arrows or the dolphin for a program. What is on the display follows.
    pub fn change_home_for_program<T>(
        &mut self,
        change: impl FnOnce(&mut Favorites, &mut AtHome) -> Result<T, ProblemCode>,
    ) -> Result<T, ProblemCode> {
        self.admit(0)?;
        let done = change(&mut self.favorites, &mut self.home)?;
        self.acts();
        self.go_on_with(&mut A::lists_changed);
        Ok(done)
    }

    /// As [`Shell::open`], for a place with what it is about: a folder, a mod.
    pub fn open_spot(&mut self, spot: &Spot) -> Result<(), ProblemCode> {
        self.begin_for_program(Effect::Listens, self.is_locked(), None, &mut |app, device| app.open_spot(spot, device))
    }

    /// Locks the device for a program, with the passcode or only its keys, and may turn it off then. What goes on stops
    /// first, as when the person locks it, but nothing that was not saved is lost.
    pub fn lock_for_program(&mut self, keys_only: bool, turns_off: bool) -> Result<(), ProblemCode> {
        self.admit(0)?;
        if !keys_only && self.settings.code.is_none() {
            return Err(ProblemCode::Invalid);
        }
        if turns_off && !self.has.turn_off {
            return Err(ProblemCode::Unsupported);
        }
        if turns_off && self.app.is_unsaved() {
            return Err(ProblemCode::Busy);
        }
        self.acts();
        self.lock_with(false, !keys_only);
        if turns_off {
            self.turn_off();
        }
        Ok(())
    }

    /// Opens the lock for a program. The link lets no program come this far that the person does not let work on a locked
    /// device, and who may do that needs no passcode.
    pub fn unlock_for_program(&mut self) -> Result<(), ProblemCode> {
        if self.refused.is_some() {
            return Err(ProblemCode::StoppedByPerson);
        }
        if self.is_ringing() {
            return Err(ProblemCode::Refused);
        }
        if self.scene.is_some() || self.fingers.is_any_down() || self.screen_says() == Says::Critical {
            return Err(ProblemCode::Busy);
        }
        if self.is_locked() {
            self.acts();
            self.uncover();
        }
        Ok(())
    }

    /// Gives the name of the screen of each notice and question that waits for the person, and since when, in
    /// milliseconds.
    pub fn each_unanswered(&self, give: &mut dyn FnMut(&str, u32)) {
        for (arrival, since) in self.guests.unanswered() {
            let look = Look::of(0, ScreenSays::Nothing, false, 0, &|eye| {
                let mut letters = [0; Voice::ROOM];
                let room = Letters::new(&mut letters);
                let to = &mut Shown::to(eye, self.known(&room));
                arrival.guest().show(arrival, 0, &mut to.of_guest(arrival, since, self.now));
            });
            give(look.name(), self.now.wrapping_sub(since));
        }
    }
}
