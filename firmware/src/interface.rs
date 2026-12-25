// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use embassy_futures::select::select;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_ui::{Condition, SdCard, Settings, Shell};

use crate::{
    display::{self, Display},
    feedback,
    keys::{self, Keys},
    light::{self, Wish},
    power,
    shared::DisplayAndCard,
    turns::Turns,
};

#[embassy_executor::task]
pub async fn run(display: display::Wires, panel: Panel, bus: &'static Turns<DisplayAndCard>, keys: keys::Wires) {
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let mut keys = Keys::new(keys);
    let settings = Settings { sound: Some(true), ..Settings::default() };
    let mut shell = Shell::new(System::default(), settings);
    shell.condition = Some(condition(None));
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    let mut now = Instant::now();
    shell.start_up(millis(now));
    loop {
        if let Some(picture) = shell.picture() {
            defmt::unwrap!(display.show(picture).await);
        }
        let new = Wish { color: shell.light(), is_display_lit: shell.is_lit() };
        if new != wish {
            wish = new;
            light::wish(wish);
        }
        let started = shell.started();
        if let Some(pattern) = started {
            feedback::play(pattern);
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
        if let Some(battery) = power::news() {
            shell.condition = Some(condition(battery.map(|battery| (battery.level, battery.is_charging))));
        }
    }
}

/// What is known of the device so far. Nothing keeps the time yet, and nothing reads the card: a screen that waited for it
/// would do so for ever.
fn condition(battery: Option<(u8, bool)>) -> Condition {
    Condition {
        battery: battery.map(|(level, _)| level),
        charging: battery.is_some_and(|(_, is_charging)| is_charging),
        card: SdCard::Missing,
        ..Condition::default()
    }
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
