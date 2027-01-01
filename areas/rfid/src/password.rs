// SPDX-License-Identifier: GPL-3.0-only

//! A password that is typed, for a copy and to unlock a card.

use oxiflipper_design::{Alphabet, Content, Keyboard, Line, Touch, Typing, View};
use oxiflipper_rfid::t5577;
use oxiflipper_tags::commands;
use oxiflipper_ui::{Around, Both, Change, Shown, Sight, Step};

use crate::{
    Done, Options, Rfid, Written,
    screen::{Purpose, Screen},
};

const NEXT: Both = Both("Next", "Próximo");
pub(crate) const PASSWORD: Both = Both("Password", "Senha");
const COPIERS_KNOW: Both = Both("Too common", "Muito comum");

pub(crate) fn show(keyboard: &Keyboard, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let words = commands(sight.language(), NEXT, COPIERS_KNOW);
    to.view("password", &View::new(sight.say(PASSWORD), Content::Keyboard { keyboard, words }));
}

/// The one of the text that has eight digits.
pub(crate) fn password_of(text: &str) -> Option<u32> {
    (text.len() == 8).then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

impl Rfid {
    pub(crate) fn ask_password(&mut self, purpose: Purpose) -> Step {
        let keyboard = Keyboard::new(Alphabet::Hex, 8).with_lengths(&[8]);
        self.open_screen(Screen::Password { keyboard, purpose, is_warned: false })
    }

    /// A key on [`Screen::Password`], with what comes after the password. It is none on any other screen.
    pub(crate) fn touch_password(
        &mut self,
        touch: Touch,
        is_ok: bool,
        around: &mut Around<'_, '_, Options>,
        typed: fn(&mut Self, Purpose, u32, &mut Options) -> Step,
    ) -> Option<Step> {
        let (turn, now) = (around.settings().turn, around.now);
        let Screen::Password { keyboard, purpose, is_warned } = &mut self.screen else { return None };
        // Whoever types has a Back of their own.
        Some(match keyboard.touch(touch, is_ok, turn, now) {
            Typing::Going => Change::Moved.into(),
            Typing::Left => self.back(),
            Typing::Saved => {
                let purpose = *purpose;
                let Some(password) = password_of(keyboard.text()) else { return Some(Change::Stay.into()) };
                if purpose == Purpose::Lock && !*is_warned && t5577::PASSWORDS.contains(&password) {
                    *is_warned = true;
                    let typed = Line::of(keyboard.text());
                    keyboard.offer(typed.as_str());
                    return Some(Change::Corrected.into());
                }
                typed(self, purpose, password, around.options)
            }
        })
    }

    /// What a program's copy or unlock came to until now.
    pub(crate) fn written(&self) -> Written {
        if let Done::Written(written) = self.done { written } else { Written::default() }
    }
}
