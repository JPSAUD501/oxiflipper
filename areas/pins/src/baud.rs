// SPDX-License-Identifier: GPL-3.0-only

//! How fast a serial line is: one of those that everybody uses, or any other that the person types.

use oxiflipper_design::{Action, Content, Dial, Dialing, Key, Name, Text, Touch, View};
use oxiflipper_ui::{Both, Shown, Sight, Stays, words::common};

use crate::{
    options::{Options, SPEEDS, Speed, around},
    tool::guarded,
    words,
};

const RANGE: Both = Both("From 100 to 4000000", "De 100 a 4000000");
const AT_MOST: Both = Both("At most 4000000", "No máximo 4000000");
const AT_LEAST: Both = Both("At least 100", "No mínimo 100");

#[derive(Stays)]
pub(crate) struct Typing(Dial);

impl Typing {
    pub fn new(speed: Speed) -> Self {
        Self(Dial::new(Text::<8>::from_format(format_args!("{:07}", speed.get())).as_str()))
    }

    pub fn show(&self, name: &'static str, sends: bool, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let action = self.speed().map(|_| guarded(Action::press(sight.say(common::USE)), sends));
        let note = match self.speed() {
            Some(_) => RANGE,
            None if self.typed() < 100 => AT_LEAST,
            None => AT_MOST,
        };
        let dialing = Dialing { dial: &self.0, unit: "baud", note: sight.say(note) };
        to.view(name, &View { action, ..View::new(Name(sight.say(words::SPEED)), Content::Dial(dialing)) });
    }

    pub fn touch(&mut self, touch: Touch) {
        if let Touch::Press(key) | Touch::Repeat(key) = touch
            && !matches!(key, Key::Ok | Key::Back)
        {
            self.0.press(key);
        }
    }

    /// There is none for a number that no port can do.
    pub fn speed(&self) -> Option<Speed> {
        let typed = self.typed();
        Some(Speed::near(typed)).filter(|speed| speed.get() == typed)
    }

    fn typed(&self) -> i32 {
        self.0.text().parse().unwrap_or(0)
    }
}

/// Whether it is none of those that a person picks from the list.
pub(crate) fn is_typed(speed: Speed) -> bool {
    !SPEEDS.contains(&speed.get())
}

/// The next one of the list. From one that was typed, it is the closest in that direction.
pub(crate) fn turned(speed: Speed, by: isize) -> Speed {
    let above = SPEEDS.iter().filter(|other| **other < speed.get()).count();
    let at = match by {
        _ if !is_typed(speed) => around(above, by, SPEEDS.len()),
        1.. => above % SPEEDS.len(),
        _ => around(above, -1, SPEEDS.len()),
    };
    SPEEDS.get(at).map_or(speed, |speed| Speed::near(*speed))
}
