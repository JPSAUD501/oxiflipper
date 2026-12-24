// SPDX-License-Identifier: GPL-3.0-only

use embassy_stm32::gpio::{Input, Level};
use embassy_time::{Duration, Ticker};
use oxiflipper_ui::Key;

/// A contact bounces for less than this, so a level read twice in a row is real.
const BOUNCE: Duration = Duration::from_millis(10);

pub struct Button<'d> {
    key: Key,
    input: Input<'d>,
    pressed_at: Level,
    last: bool,
    settled: bool,
}

impl<'d> Button<'d> {
    pub fn new(key: Key, input: Input<'d>, pressed_at: Level) -> Self {
        Self { key, input, pressed_at, last: false, settled: false }
    }

    fn was_pressed(&mut self) -> bool {
        let pressed = self.input.get_level() == self.pressed_at;
        let changed = pressed == self.last && pressed != self.settled;
        self.last = pressed;
        if changed {
            self.settled = pressed;
        }
        changed && pressed
    }
}

pub struct Keys<'d> {
    buttons: [Button<'d>; 6],
    ticker: Ticker,
}

impl<'d> Keys<'d> {
    pub fn new(buttons: [Button<'d>; 6]) -> Self {
        Self { buttons, ticker: Ticker::every(BOUNCE) }
    }

    pub async fn next(&mut self) -> Key {
        loop {
            self.ticker.next().await;
            // It stops at the first one pressed. The others are read on the next tick, so none is lost.
            if let Some(key) = self.buttons.iter_mut().find_map(|button| button.was_pressed().then_some(button.key)) {
                return key;
            }
        }
    }
}
