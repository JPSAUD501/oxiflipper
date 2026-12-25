// SPDX-License-Identifier: GPL-3.0-only

use embassy_stm32::gpio::{Input, Level};
use embassy_time::{Duration, Instant, Ticker};
use oxiflipper_design::Key;
use oxiflipper_ui::{App, Shell};

/// A contact bounces for less than this, so a level read twice in a row is real.
const BOUNCE: Duration = Duration::from_millis(10);

pub struct Button<'d> {
    key: Key,
    input: Input<'d>,
    pressed_at: Level,
    last: bool,
    is_down: bool,
}

impl<'d> Button<'d> {
    pub fn new(key: Key, input: Input<'d>, pressed_at: Level) -> Self {
        Self { key, input, pressed_at, last: false, is_down: false }
    }

    /// Whether it is down now, when that has just changed.
    fn change(&mut self) -> Option<bool> {
        let pressed = self.input.get_level() == self.pressed_at;
        let changed = pressed == self.last && pressed != self.is_down;
        self.last = pressed;
        if changed {
            self.is_down = pressed;
        }
        changed.then_some(pressed)
    }
}

pub struct Buttons<'d> {
    buttons: [Button<'d>; 6],
    ticker: Ticker,
}

impl<'d> Buttons<'d> {
    pub fn new(buttons: [Button<'d>; 6]) -> Self {
        Self { buttons, ticker: Ticker::every(BOUNCE) }
    }

    /// Waits for the next moment to read them, and tells the shell what it was like.
    pub async fn read(&mut self, shell: &mut Shell<impl App>) {
        self.ticker.next().await;
        // The clock of the interface goes round every 49 days, which it allows for.
        let now = Instant::now().as_millis() as u32;
        // It stops at the first one that changed. The others are read on the next tick, so none is lost, and the picture
        // is drawn in between.
        let change = self.buttons.iter_mut().find_map(|button| Some((button.key, button.change()?)));
        match change {
            Some((key, true)) => shell.down(key, now),
            Some((key, false)) => shell.up(key, now),
            None => shell.tick(now),
        }
    }
}
