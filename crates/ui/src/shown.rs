// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Canvas, View,
    system::{Lock, Passcode, Prompt},
};

use crate::{arrows::AtHome, condition::Condition};

/// What a screen can say of the device, besides its settings.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    /// There is none while nobody knows how the device is.
    pub condition: Option<&'a Condition>,
    pub home: &'a AtHome,
}

/// One screen, as a value. The display draws it and a program reads it, so both are told the same.
#[derive(Clone, Copy)]
pub(crate) enum Seen<'a> {
    View(&'a View<'a>),
    Prompt(&'a Prompt<'a>),
    Lock(&'a Lock<'a>),
    Passcode(&'a Passcode<'a>),
}

/// Whoever looks at it.
pub(crate) trait Eye {
    fn see(&mut self, area: &'static str, name: &'static str, seen: Seen<'_>);
}

/// Where a screen shows itself, with the name that programs, scripts and the pictures of the documentation know it by.
/// The name is the same in every language and never changes: "learned". What comes before it is the name of the area,
/// which the registry gives, so no screen can say the wrong one.
pub struct Shown<'a> {
    eye: &'a mut dyn Eye,
    area: &'static str,
    known: Known<'a>,
}

impl<'a> Shown<'a> {
    pub(crate) fn to(eye: &'a mut dyn Eye, known: Known<'a>) -> Self {
        Self { eye, area: "", known }
    }

    pub const fn known(&self) -> Known<'a> {
        self.known
    }

    pub fn view(&mut self, name: &'static str, view: &View<'_>) {
        self.eye.see(self.area, name, Seen::View(view));
    }

    pub fn prompt(&mut self, name: &'static str, prompt: &Prompt<'_>) {
        self.eye.see(self.area, name, Seen::Prompt(prompt));
    }

    /// For a screen of this area. The registry gives it.
    pub fn of(&mut self, area: &'static str) -> Shown<'_> {
        Shown { eye: self.eye, area, known: self.known }
    }
}

/// It draws what it sees.
pub(crate) struct Painter<'c, 'f>(pub &'c mut Canvas<'f>);

impl Eye for Painter<'_, '_> {
    fn see(&mut self, _: &'static str, _: &'static str, seen: Seen<'_>) {
        match seen {
            Seen::View(view) => view.draw(self.0),
            Seen::Prompt(prompt) => prompt.draw(self.0),
            Seen::Lock(lock) => lock.draw(self.0),
            Seen::Passcode(passcode) => passcode.draw(self.0),
        }
    }
}
