// SPDX-License-Identifier: GPL-3.0-only

//! What somebody types on the cable. For the person it is one more program that acts: the display shows it in the same
//! way, and the same Back stops it.

use oxiflipper_design::Signal;
use oxiflipper_protocol::oxi::{Effect, ProblemCode};

use super::{ACTED, App, Does, Shell};
use crate::{
    area::Spot,
    beside::Beside,
    work::{By, Permit, Program, Work as _},
};

/// A command that does more than read, or that did a moment ago.
pub(super) struct Typed {
    /// None once it is over.
    does: Option<Effect>,
    since: u32,
}

impl<A: App> Shell<A> {
    /// Says what the command that runs does, or what the last one left on, by the strongest thing that it can do. `None` is
    /// for when nothing does any more. Whoever has the command line calls it with each change, and as often as
    /// [`Shell::tick`] while something runs. When it says no, the command has to end now, for this reason.
    pub fn terminal(&mut self, does: Option<Effect>) -> Result<(), ProblemCode> {
        let does = does.filter(|effect| *effect > Effect::Reads);
        let refused = if self.refused.is_some() { Some(ProblemCode::StoppedByPerson) } else { None };
        let refused = refused.or(self.is_locked().then_some(ProblemCode::Locked));
        let ran = self.typed.as_ref().is_some_and(|typed| typed.does.is_some());
        match (does, refused) {
            (Some(_), Some(refused)) => {
                self.typed = None;
                return Err(refused);
            }
            (Some(_), None) => {
                self.typed = Some(Typed { does, since: self.now });
                if !ran {
                    (self.lit, self.is_stale) = (Some(self.now), true);
                }
            }
            (None, _) if ran => self.typed = Some(Typed { does, since: self.now }),
            (None, _) => {}
        }
        Ok(())
    }

    /// For the command that [`Shell::terminal`] was told of last. It has none when it only listens.
    pub fn permit_terminal(&self) -> Option<Permit> {
        let effect = self.typed.as_ref()?.does.filter(|effect| *effect > Effect::Listens)?;
        Some(Permit::new(By::Agent, effect, &Program::default()))
    }

    /// Opens the screen that shows what a command does, when nothing is in its way. Nothing is sent by it.
    pub fn show_typed(&mut self, spot: &Spot) -> Result<(), ProblemCode> {
        self.begin_for_program(Effect::Listens, self.is_locked(), None, &mut |app, device| app.go(spot, device))
    }

    /// Turns a switch of the device for a command, after [`Shell::terminal`] said that it may do that much. It is on until
    /// somebody turns it off, as with [`Shell::goes_on`], and the Back that stops a program turns it off.
    pub fn turn_typed(&mut self, beside: Beside, is_on: bool) -> Result<(), ProblemCode> {
        if is_on && (!beside.lasts() || self.app.lasting(beside).is_none()) {
            return Err(ProblemCode::Unsupported);
        }
        self.turn(beside, is_on, Does { sends: true, ..Does::default() }, By::Agent);
        Ok(())
    }

    /// Whether the person has something in the area of this name that is saved nowhere, and a command would take its place.
    pub fn has_unsaved(&self, area: &str) -> bool {
        self.app.has_unsaved(area)
    }

    /// Something came for the person who typed the command, such as a message from another device.
    pub fn tell_typed(&mut self) {
        if self.is_typed_going_on() {
            self.say_once(Some(Signal::DoneQuietly.pattern()));
        }
    }

    /// What the job with this number is called, for a command that finds its place taken.
    pub fn name_of(&self, number: u32) -> Option<&str> {
        let given = self.given.as_ref().filter(|given| given.number == number).map(|given| given.work.name());
        given.or_else(|| self.name_beside(number))
    }

    /// Whether a command does something now, so that the device stays open.
    pub(super) fn is_typed_going_on(&self) -> bool {
        self.typed.as_ref().is_some_and(|typed| typed.does.is_some())
    }

    /// For how long the display still says that a command did something, in milliseconds.
    pub(super) fn typed_ends_in(&self) -> Option<u32> {
        let typed = self.typed.as_ref().filter(|typed| typed.does.is_none())?;
        Some(ACTED.saturating_sub(self.now.wrapping_sub(typed.since)))
    }

    pub(super) fn forget_typed(&mut self) {
        let now = self.now;
        self.typed = self.typed.take().filter(|typed| typed.does.is_some() || now.wrapping_sub(typed.since) < ACTED);
    }
}
