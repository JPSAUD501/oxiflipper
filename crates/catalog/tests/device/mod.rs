// SPDX-License-Identifier: GPL-3.0-only

//! The shell with a clock and with fingers.

use oxiflipper_catalog::System;
use oxiflipper_design::{Key, Text, Turn};
use oxiflipper_ui::{Condition, Date, Language, Settings, Shell};

pub struct Device {
    pub shell: Shell<System>,
    now: u32,
}

impl Device {
    pub fn new(system: System, turn: Turn, language: Language) -> Self {
        let settings = Settings::new(language, turn);
        let mut shell = Shell::new(system, settings);
        shell.condition = Some(Condition {
            time: Text::of("14:32"),
            date: Some(Date { weekday: 5, day: 25, month: 12 }),
            battery: Some(78),
            name: Text::of("Tucano"),
            ..Condition::default()
        });
        Self { shell, now: 0 }
    }

    /// Presses a key as the person sees it, and gives them the time to see what it did. `meanwhile` is done all the time.
    pub fn press_for(&mut self, key: Key, milliseconds: u32, meanwhile: &mut dyn FnMut(&mut Self)) {
        // Even the end of the key is for the way the picture was as it went down.
        let key = self.shell.settings.turn.pressed(key);
        self.shell.down(key, self.now);
        meanwhile(self);
        self.wait_and(milliseconds, meanwhile);
        self.shell.up(key, self.now);
        meanwhile(self);
        self.wait_and(400, meanwhile);
    }

    pub fn wait_and(&mut self, milliseconds: u32, meanwhile: &mut dyn FnMut(&mut Self)) {
        for _ in 0..milliseconds / 10 {
            self.now += 10;
            self.shell.tick(self.now);
            meanwhile(self);
        }
    }

    /// The name of the screen that is on.
    pub fn screen(&mut self) -> String {
        self.shell.look(0).name().to_owned()
    }
}
