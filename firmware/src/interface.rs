// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use core::{
    future::{Future, pending},
    mem::MaybeUninit,
    pin::pin,
};

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Key, Signal};
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_rescue::Mode;
use oxiflipper_services::battery::Notice;
use oxiflipper_ui::{
    Ending, Settings, Shell, Told,
    oxi::ProblemCode,
    settings::{Clock, Hours},
};

use crate::{
    calendar,
    display::{self, Display},
    feedback,
    keys::{self, Keys},
    light::{self, Wish},
    platform::{condition, rooms::Slot},
    power,
    restart::restart,
    rooms::{Rooms, Shelves},
    shared::DisplayAndCard,
    trial::Trial,
    turns::Turns,
};

pub struct Wires {
    pub display: display::Wires,
    pub panel: Panel,
    pub bus: &'static Turns<DisplayAndCard>,
    pub keys: keys::Wires,
    pub shelves: &'static Shelves,
    pub slot: Slot,
}

#[embassy_executor::task]
pub async fn run(wires: Wires) {
    let Wires { display, panel, bus, keys, shelves, mut slot } = wires;
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let mut keys = Keys::new(keys);
    let shell = shell(shelves);
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    // One that was for an alarm is not for the shell when it comes up either.
    let mut taken = None::<Key>;
    // Whether the battery was low, and empty. The person hears of both, and nobody lets their screens come yet.
    let mut had = (false, false);
    let mut now = Instant::now();
    shell.start_up(millis(now));
    let mut trial = Trial::default();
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
        let look = Timer::at(now + Duration::from_millis(pace.wait(millis(now), is_busy).into()));
        // Code that somebody waits for and a card that goes in or out do not wait for the next look.
        let mut next = pin!(async {
            match select(select(shelves.news(), slot.next()), look).await {
                Either::First(news) => Some(news),
                Either::Second(()) => None,
            }
        });
        // The bus can be the card's for a while. The keys go on then, and what is drawn after it is the newest picture.
        let news = loop {
            let keys = only_if(contacts.is_at_rest(), keys.close());
            let mine = match select3(only_if(shell.is_due(), turn.as_mut()), keys, next.as_mut()).await {
                Either3::First(mine) => mine,
                Either3::Second(()) => break None,
                Either3::Third(news) => break news,
            };
            if let Some(picture) = shell.picture() {
                defmt::unwrap!(display.show(mine, picture));
                trial.shows(Instant::now());
            }
            turn.set(bus.take());
        };
        now = Instant::now();
        trial.goes_on(now);

        let mut touch = contacts.read(keys.closed());
        match touch {
            Some((key, true)) => {
                power::used();
                if calendar::ringing().is_some() {
                    if key == Key::Back {
                        calendar::snooze()
                    } else {
                        calendar::stop()
                    }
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
        match news {
            Some(Either::First(how)) => shell.arrived(how),
            Some(Either::Second(card)) => shell.sd_card(card),
            None => {}
        }
        // Nobody here does the works of the areas yet, and a screen that waits for one has to hear that.
        if let Some(order) = shell.order(|_| Some(0)) {
            shell.tell(order.number, Told::Over(Ending::Failed(ProblemCode::Unsupported)));
        }
        look_at_the_device(shell);
        let power = power::known();
        let has = (power.is_low, power.empty != Notice::None);
        if has.0 && !had.0 || has.1 && !had.1 {
            feedback::play(Signal::Attention.pattern());
        }
        had = has;
        if shell.is_off() {
            power::turn_off();
        }
        if power::is_cut() {
            // A key turns it on again.
            while keys.closed() != 0 {
                Timer::after_millis(20).await;
            }
            keys.close().await;
            restart(Mode::Normal);
        }
    }
}

/// Made here and not in the task, which would need the room for a second one on the stack each time that it runs.
#[inline(never)]
fn shell(shelves: &'static Shelves) -> &'static mut Shell<System<Rooms>> {
    let kept = calendar::system();
    let hours = if kept.has_twelve_hours() { Hours::H12 } else { Hours::H24 };
    let settings = Settings {
        sound: Some(true),
        is_left_handed: kept.is_left_handed(),
        clock: Clock { hours, ..Clock::default() },
        ..Settings::default()
    };
    let place = defmt::unwrap!(cortex_m::singleton!(: MaybeUninit<Shell<System<Rooms>>> = MaybeUninit::uninit()));
    let shell = Shell::new_in(place, || System::new(Rooms(shelves)), settings);
    shell.has.turn_off = true;
    shell
}

/// Apart, because the text of the time is made in there.
#[inline(never)]
fn look_at_the_device(shell: &mut Shell<System<Rooms>>) {
    shell.condition = Some(condition::now(&shell.settings.clock));
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
