// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use core::{
    future::{Future, pending},
    pin::pin,
};

use embassy_futures::select::{Either3, select3};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Line, Turn};
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_ui::{Condition, Language, Settings, Shell};

use crate::{
    display::{self, Display},
    feedback,
    keys::{self, Keys},
    light::{self, Wish},
    power,
    shared::DisplayAndCard,
    trial,
    turns::Turns,
};

const MINUTE: u32 = 60_000;
/// How long a new firmware has to show screens and hear keys before it counts as one that works.
const TRIAL: Duration = Duration::from_secs(5);

#[embassy_executor::task]
pub async fn run(display: display::Wires, panel: Panel, bus: &'static Turns<DisplayAndCard>, keys: keys::Wires) {
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let mut keys = Keys::new(keys);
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
    let mut trial = Some(now + TRIAL);
    let mut turn = pin!(bus.take());
    loop {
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
        if !shell.is_due() {
            // A place in the line that nobody asks about any more would keep the card waiting.
            turn.set(bus.take());
        }
        let mut next = pin!(Timer::at(now + Duration::from_millis(pace.wait(millis(now), is_busy).into())));
        // The bus can be the card's for a while. The keys go on then, and what is drawn after it is the newest picture.
        while let Either3::First(mine) =
            select3(only_if(shell.is_due(), turn.as_mut()), only_if(contacts.is_at_rest(), keys.close()), next.as_mut())
                .await
        {
            if let Some(picture) = shell.picture() {
                defmt::unwrap!(display.show(mine, picture));
            }
            turn.set(bus.take());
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
        if let Some(battery) = power::news() {
            // Nothing keeps the time yet.
            let time = Line::default();
            shell.condition =
                battery.map(|battery| Condition { time, battery: battery.level, charging: battery.is_charging });
        }
    }
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
