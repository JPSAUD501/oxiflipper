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
use oxiflipper_design::Key;
use oxiflipper_parts::{
    gauge::is_tired,
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_services::{
    battery::{Reading, Use},
    calendar::{seconds, weekday},
    kept::Boot,
};
use oxiflipper_ui::{
    Condition, Date, Ending, Half, SdCard, Settings, Shell, Told,
    oxi::ProblemCode,
    settings::{Clock, Hours, Midnight},
};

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

/// In seconds.
const FROM_1970_TO_2000: u64 = 946_684_800;

pub struct Wires {
    pub display: display::Wires,
    pub panel: Panel,
    pub bus: &'static Turns<DisplayAndCard>,
    pub keys: keys::Wires,
}

#[embassy_executor::task]
pub async fn run(wires: Wires) {
    let Wires { display, panel, bus, keys } = wires;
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
        // Nothing here writes to the flash yet, so the lock says that a wrong passcode could not be counted.
        if let Some(record) = shell.lock_to_keep() {
            shell.lock_is_kept(&record, false);
        }
        // Nobody here does the works of the areas yet, and a screen that waits for one has to hear that.
        if let Some(order) = shell.order(|_| Some(0)) {
            shell.tell(order.number, Told::Over(Ending::Failed(ProblemCode::Unsupported)));
        }
        if let Some(battery) = power::news() {
            shell.condition = Some(condition(&shell.settings.clock, battery));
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
    let kept = calendar::system();
    let hours = if kept.has_twelve_hours() { Hours::H12 } else { Hours::H24 };
    let settings = Settings {
        sound: Some(true),
        is_left_handed: kept.is_left_handed(),
        clock: Clock { hours, ..Clock::default() },
        ..Settings::default()
    };
    let place = defmt::unwrap!(cortex_m::singleton!(: MaybeUninit<Shell<System>> = MaybeUninit::uninit()));
    let shell = Shell::new_in(place, System::default, settings);
    shell.has.turn_off = true;
    shell.condition = Some(condition(&shell.settings.clock, None));
    // No area gets the card yet.
    shell.sd_card(SdCard::Missing);
    shell
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

/// What is known of the device now.
fn condition(clock: &Clock, battery: Option<(Reading, Use)>) -> Condition {
    let mut condition = Condition {
        battery: battery.map(|(battery, _)| battery.level),
        charging: matches!(battery, Some((_, Use::Charging))),
        has_cable: battery.is_some_and(|(_, does)| does != Use::Feeds),
        is_battery_tired: battery.is_some_and(|(battery, _)| is_tired(battery.health.into())),
        ..Condition::default()
    };
    let now = calendar::now();
    // A clock that lost its power goes on from the first day that it knows, and that is no time to show.
    let Some(moment) = seconds(now).filter(|_| now.year > 2000) else { return condition };
    let (hour, half) = match clock.hours {
        Hours::H24 => (now.hour, None),
        Hours::H12 => {
            let hour = match now.hour % 12 {
                0 if clock.midnight == Midnight::Twelve => 12,
                hour => hour,
            };
            (hour, Some(if now.hour < 12 { Half::Morning } else { Half::Afternoon }))
        }
    };
    // It is always short enough.
    let _ = write!(condition.time, "{hour:02}:{:02}", now.minute);
    (condition.seconds, condition.half) = (now.second, half);
    // The chip begins its week on a Monday.
    condition.date = Some(Date { weekday: (weekday(moment) + 1) % 7, day: now.day, month: now.month });
    condition.clock = FROM_1970_TO_2000 + u64::from(moment);
    condition
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
