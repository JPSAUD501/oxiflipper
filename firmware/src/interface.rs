// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use core::fmt::Write;

use embassy_futures::select::select;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Key, Line, Turn};
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_services::{battery::Use, kept::Boot};
use oxiflipper_ui::{Condition, Language, Settings, Shell, System};

use crate::{
    calendar,
    display::{self, Display},
    feedback,
    keys::{self, Keys},
    light::{self, Wish},
    power,
    restart::restart,
    shared::DisplayAndCard,
    turns::Turns,
};

const MINUTE: u32 = 60_000;

#[embassy_executor::task]
pub async fn run(display: display::Wires, panel: Panel, bus: &'static Turns<DisplayAndCard>, keys: keys::Wires) {
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let mut keys = Keys::new(keys);
    let settings = Settings {
        language: Language::English,
        turn: Turn::Landscape,
        is_left_handed: calendar::system().is_left_handed(),
        sound: Some(true),
        code: None,
        lock_after: Some(MINUTE),
    };
    let mut shell = Shell::new(System::new(), settings);
    shell.can_turn_off = true;
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    // One that was for an alarm is not for the shell when it comes up either.
    let mut taken = None::<Key>;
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

        let mut touch = contacts.read(keys.closed());
        match touch {
            Some((key, true)) => {
                power::used();
                if calendar::key(key == Key::Back) {
                    taken = Some(key);
                    touch = None;
                }
            }
            Some((key, false)) if taken == Some(key) => (taken, touch) = (None, None),
            _ => {}
        }
        match touch {
            Some((key, true)) => shell.down(key, millis(now)),
            Some((key, false)) => shell.up(key, millis(now)),
            None => shell.tick(millis(now)),
        }
        if let Some(battery) = power::news() {
            shell.condition = battery.map(|(battery, does)| Condition {
                time: time_of_day(),
                battery: battery.level,
                charging: does == Use::Charging,
            });
        }
        if shell.is_off() {
            power::turn_off();
        }
        if power::is_ending() {
            // Only a cable keeps the device going after that. Then a key turns it on again.
            while keys.closed() != 0 {
                Timer::after_millis(20).await;
            }
            keys.close().await;
            restart(Boot::Firmware);
        }
    }
}

fn time_of_day() -> Line {
    let now = calendar::now();
    let hour = match now.hour % 12 {
        _ if !calendar::system().has_twelve_hours() => now.hour,
        0 => 12,
        hour => hour,
    };
    let mut line = Line::default();
    // It is always short enough.
    let _ = write!(line, "{hour:02}:{:02}", now.minute);
    line
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
