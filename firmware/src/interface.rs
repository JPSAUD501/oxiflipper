// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use embassy_futures::select::select;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_ui::{Condition, Ending, SdCard, Settings, Shell, Told, oxi::ProblemCode};

use crate::{
    display::{self, Display},
    feedback,
    keys::{self, Keys},
    light::{self, Wish},
    power::{self, Battery},
    shared::DisplayAndCard,
    trial,
    turns::Turns,
};

/// How long a new firmware has to show screens and hear keys before it counts as one that works.
const TRIAL: Duration = Duration::from_secs(5);

#[embassy_executor::task]
pub async fn run(display: display::Wires, panel: Panel, bus: &'static Turns<DisplayAndCard>, keys: keys::Wires) {
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let mut keys = Keys::new(keys);
    let settings = Settings { sound: Some(true), ..Settings::default() };
    let mut shell = Shell::new(System::default(), settings);
    shell.condition = Some(condition(None));
    // Nothing reads it yet.
    shell.sd_card(SdCard::Missing);
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    let mut now = Instant::now();
    shell.start_up(millis(now));
    let mut trial = Some(now + TRIAL);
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
        if trial.is_some_and(|end| now > end) {
            trial = None;
            trial::passed();
        }

        match contacts.read(keys.closed()) {
            Some((key, true)) => shell.down(key, millis(now)),
            Some((key, false)) => shell.up(key, millis(now)),
            None => shell.tick(millis(now)),
        }
        // Nothing here writes to the flash yet, so the lock says that a wrong passcode could not be counted.
        if let Some(record) = shell.lock_to_keep() {
            shell.lock_is_kept(&record, false);
        }
        // Nobody here does the works of the areas yet, and a screen that waits for one has to hear that.
        if let Some(order) = shell.order(|_| Some(0)) {
            shell.tell(order.number, Told::Over(Ending::Failed(ProblemCode::Unsupported)));
        }
        if let Some(battery) = power::news() {
            shell.condition = Some(condition(battery.as_ref()));
        }
    }
}

/// What is known of the device so far. Nothing keeps the time yet.
fn condition(battery: Option<&Battery>) -> Condition {
    Condition {
        battery: battery.map(|battery| battery.level),
        battery_health: battery.map(|battery| battery.health),
        charging: battery.is_some_and(|battery| battery.is_charging),
        ..Condition::default()
    }
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
