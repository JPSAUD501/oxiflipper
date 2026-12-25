// SPDX-License-Identifier: GPL-3.0-only

//! The shell with a clock and with fingers.

use oxiflipper_catalog::System;
use oxiflipper_design::{Key, Turn};
use oxiflipper_protocol::oxi::{ScreenContent, ScreenRow};
use oxiflipper_ui::{Language, Settings, Shell};

pub struct Device {
    pub shell: Shell<System>,
    pub now: u32,
}

impl Device {
    pub fn new(system: System, turn: Turn, language: Language) -> Self {
        let settings = Settings::new(language, turn);
        Self { shell: Shell::of_scene(system, settings), now: 0 }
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

    /// Every row of the screen that is on, and whether it is the selected one. A program reads a long list in parts.
    #[allow(dead_code, reason = "each file of tests is a program of its own, and not all of them read rows")]
    pub fn rows(&mut self) -> Vec<(String, bool)> {
        let text = |row: &ScreenRow<'_>| (row.text.map_or("", |text| text.text).to_owned(), row.is_selected);
        let mut all = Vec::new();
        loop {
            let count = self.shell.look(all.len()).lend(|screen| {
                let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
                all.extend(rows.rows.iter().map(text));
                rows.count as usize
            });
            if all.len() >= count {
                return all;
            }
        }
    }

    #[allow(dead_code, reason = "see `rows`")]
    pub fn selected(&mut self) -> String {
        self.rows().into_iter().find(|(_, is_selected)| *is_selected).expect("one is selected").0
    }
}
