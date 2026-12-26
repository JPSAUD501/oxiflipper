// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use core::{
    fmt::Write,
    future::{Future, pending},
    mem::MaybeUninit,
    pin::pin,
};

use embassy_futures::select::{Either3, select3};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Key, Line};
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_services::{battery::Use, kept::Boot};
use oxiflipper_ui::{Condition, Settings, Shell};

use crate::{
    calendar,
    display::{self, Display},
    feedback,
    keys::{self, Keys},
    light::{self, Wish},
    power,
    restart::restart,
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
    let shell = shell();
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    // One that was for an alarm is not for the shell when it comes up either.
    let mut taken = None::<Key>;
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

/// Made here and not in the task, which would need the room for a second one on the stack each time that it runs.
#[inline(never)]
fn shell() -> &'static mut Shell<System> {
    let is_left_handed = calendar::system().is_left_handed();
    let settings = Settings { sound: Some(true), is_left_handed, ..Settings::default() };
    let place = defmt::unwrap!(cortex_m::singleton!(: MaybeUninit<Shell<System>> = MaybeUninit::uninit()));
    let shell = Shell::new_in(place, System::default(), settings);
    shell.has.turn_off = true;
    shell
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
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
