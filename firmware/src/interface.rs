// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use embassy_futures::select::select;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Line, Turn};
use oxiflipper_parts::keys::{Contacts, Pace};
use oxiflipper_ui::{Condition, Language, Settings, Shell};

use crate::{
    display::Display,
    feedback::Patterns,
    keys::Keys,
    light::{Wish, Wishes},
    power::Batteries,
};

const MINUTE: u32 = 60_000;

pub async fn run(mut display: Display, mut keys: Keys, wishes: &Wishes, patterns: &Patterns, batteries: &Batteries) {
    let settings = Settings {
        language: Language::English,
        turn: Turn::Landscape,
        is_left_handed: false,
        sound: Some(true),
        code: None,
        lock_after: Some(MINUTE),
    };
    let mut shell = Shell::new(System::default(), settings);
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    let mut now = Instant::now();
    shell.start_up(millis(now));
    loop {
        if let Some(picture) = shell.picture() {
            defmt::unwrap!(display.show(picture));
        }
        let new = Wish { color: shell.light(), is_display_lit: shell.is_lit() };
        if new != wish {
            wish = new;
            wishes.signal(wish);
        }
        let started = shell.started();
        if let Some(pattern) = started {
            patterns.signal(pattern);
        }

        let is_busy = wish != Wish::default() || started.is_some() || !contacts.is_at_rest();
        let next = Timer::at(now + Duration::from_millis(pace.wait(millis(now), is_busy).into()));
        if contacts.is_at_rest() {
            select(next, keys.close()).await;
        } else {
            next.await;
        }
        now = Instant::now();

        match contacts.read(keys.closed()) {
            Some((key, true)) => shell.down(key, millis(now)),
            Some((key, false)) => shell.up(key, millis(now)),
            None => shell.tick(millis(now)),
        }
        if let Some(battery) = batteries.try_take() {
            // Nothing keeps the time yet.
            let time = Line::default();
            shell.condition =
                battery.map(|battery| Condition { time, battery: battery.level, charging: battery.is_charging });
        }
    }
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
