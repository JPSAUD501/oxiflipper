// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Battery, Canvas, Content, Gauge, Mark, Status, View,
    system::{Lock, Passcode, Prompt},
};

use crate::beside::{Goes, Marks};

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
    goes: Goes,
}

impl<'a> Shown<'a> {
    pub(crate) fn to(eye: &'a mut dyn Eye) -> Self {
        Self { eye, area: "", goes: Goes::default() }
    }

    pub(crate) fn beside(self, goes: Goes) -> Self {
        Self { goes, ..self }
    }

    /// What goes on beside the screen that is shown.
    pub const fn goes(&self) -> Goes {
        self.goes
    }

    pub fn view(&mut self, name: &'static str, view: &View<'_>) {
        self.eye.see(self.area, name, Seen::View(view));
    }

    pub fn prompt(&mut self, name: &'static str, prompt: &Prompt<'_>) {
        self.eye.see(self.area, name, Seen::Prompt(prompt));
    }

    /// How many steps were given, and never which ones. Only for a screen that is
    /// [`is_only_for_person`](crate::Nature::is_only_for_person).
    pub fn passcode(&mut self, name: &'static str, passcode: &Passcode<'_>) {
        self.eye.see(self.area, name, Seen::Passcode(passcode));
    }

    /// For a screen of this area. The registry gives it.
    pub fn of(&mut self, area: &'static str) -> Shown<'_> {
        Shown { eye: self.eye, area, goes: self.goes }
    }
}

/// It draws what it sees.
pub(crate) struct Painter<'c, 'f> {
    pub canvas: &'c mut Canvas<'f>,
    /// What goes on beside a screen is on it, too, without the screen having to say so.
    pub marks: Marks,
}

/// A line with nothing in it but the marks.
pub(crate) fn only(marks: &[Mark]) -> Status<'_> {
    let battery = Battery { gauge: Gauge::Hidden, ..Battery::default() };
    Status { marks, battery, ..Status::default() }
}

impl Painter<'_, '_> {
    fn view(&mut self, view: &View<'_>) {
        if self.marks.is_empty() || view.status.is_some() {
            return view.draw(self.canvas);
        }
        self.marks.lend(|marks| {
            let status = only(marks);
            // Where there is no title there is no line to put them in.
            if view.title.text().is_empty() || matches!(view.content, Content::Drawing(_)) {
                view.draw(self.canvas);
                status.draw_over(self.canvas);
            } else {
                View { status: Some(status), ..*view }.draw(self.canvas);
            }
        });
    }
}

impl Eye for Painter<'_, '_> {
    fn see(&mut self, _: &'static str, _: &'static str, seen: Seen<'_>) {
        match seen {
            Seen::View(view) => self.view(view),
            Seen::Prompt(prompt) => prompt.draw(self.canvas),
            Seen::Lock(lock) => lock.draw(self.canvas),
            Seen::Passcode(passcode) => passcode.draw(self.canvas),
        }
    }
}
