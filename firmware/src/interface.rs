// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys, time and what the jobs say go in. What the person sees, hears and feels comes out, and what is to
//! be done.

use core::{
    future::{Future, pending},
    mem::MaybeUninit,
    pin::pin,
};

use embassy_futures::{
    select::{Either4, select4},
    yield_now,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Key, Signal};
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_services::{battery::Notice, kept::Boot};
use oxiflipper_ui::Shell;

use crate::{
    areas::{self, App},
    calendar,
    card::Keeper,
    display::{self, Display},
    feedback,
    keys::{self, Keys},
    light::{self, Wish},
    platform::{
        chosen::{self, Chosen},
        condition,
        jobs::Foreman,
        presence::Presence,
        roles::Roles,
    },
    ports::store::Store,
    power,
    restart::restart,
    shared::DisplayAndCard,
    trial,
    turns::Turns,
};

/// How long a new firmware has to show screens and hear keys before it counts as one that works.
const TRIAL: Duration = Duration::from_secs(5);
/// How long the device waits for what is not written yet before it ends. By then something hangs, and that must not keep
/// it on.
const WRITTEN_WITHIN: Duration = Duration::from_millis(3500);

/// Who hears of what the person does.
pub struct Around {
    pub foreman: &'static Foreman,
    pub store: &'static Store,
    pub keeper: &'static Keeper,
    pub roles: &'static Roles,
}

#[embassy_executor::task]
pub async fn run(
    display: display::Wires,
    panel: Panel,
    bus: &'static Turns<DisplayAndCard>,
    keys: keys::Wires,
    around: Around,
) {
    let Around { foreman, store, keeper, roles } = around;
    // The others get a turn after each part of the start, which together would keep them waiting for too long.
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    yield_now().await;
    let mut keys = Keys::new(keys);
    let shell = shell(store);
    let mut chosen = Chosen::bring_back(shell, store);
    let mut presence = Presence::new(roles, keeper);
    yield_now().await;
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    // One that was for an alarm is not for the shell when it comes up either.
    let mut taken = None::<Key>;
    // Whether the battery was low, and empty. The person hears of both, and they have no screen here yet.
    let mut had = (false, false);
    // When the keys were read last.
    let mut now = Instant::now();
    shell.start_up(millis(now));
    let mut trial = Some(now + TRIAL);
    let mut turn = pin!(bus.take());
    loop {
        foreman.round(shell, areas::needs);
        chosen.look(shell);
        presence.look(shell);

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
        let news = loop {
            let is_due = shell.is_due() || display.is_behind();
            // The keys go before the news, or a job with much to say would keep them waiting.
            let first = select4(
                only_if(is_due, turn.as_mut()),
                only_if(contacts.is_at_rest(), keys.close()),
                next.as_mut(),
                foreman.news(),
            );
            let mine = match first.await {
                Either4::First(mine) => mine,
                Either4::Second(()) | Either4::Third(()) => break None,
                Either4::Fourth(news) => break Some(news),
            };
            if let Some(picture) = shell.picture() {
                yield_now().await;
                defmt::unwrap!(display.show(mine, picture));
            } else {
                defmt::unwrap!(display.adjust(mine));
            }
            turn.set(bus.take());
        };
        if let Some(news) = news {
            shell.tell(news.number, news.told);
            shell.tick(millis(Instant::now()));
            // The keys need their time between two looks, so they are read when it is over.
            continue;
        }

        now = Instant::now();
        if trial.is_some_and(|end| now > end) {
            trial = None;
            trial::passed();
        }

        let mut touch = contacts.read(keys.closed());
        if let Some((_, is_down)) = touch {
            store.key_pressed();
            feedback::key(is_down);
        }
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
        shell.condition = Some(condition::now());
        let power = power::known();
        let has = (power.is_low, power.empty != Notice::None);
        if has.0 && !had.0 || has.1 && !had.1 {
            feedback::play(Signal::Attention.pattern());
        }
        had = has;
        if shell.is_off() {
            // Nobody wants the job any more, and what it held still can be written.
            foreman.round(shell, areas::needs);
            chosen.look(shell);
            store.all_written(WRITTEN_WITHIN).await;
            power::turn_off();
        }
        if power::is_ending() {
            // Only a cable keeps the device going after that. Then a key turns it on again.
            while keys.closed() != 0 {
                Timer::after_millis(20).await;
            }
            keys.close().await;
            store.all_written(WRITTEN_WITHIN).await;
            restart(Boot::Firmware);
        }
    }
}

/// Made here and not in the task, which would need the room for a second one on the stack each time that it runs.
#[inline(never)]
fn shell(store: &Store) -> &'static mut Shell<App> {
    let place = defmt::unwrap!(cortex_m::singleton!(: MaybeUninit<Shell<App>> = MaybeUninit::uninit()));
    let shell = Shell::new_in(place, App::default(), chosen::first(store));
    (shell.has.volume, shell.has.light, shell.has.turn_off) = (true, true, true);
    shell
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
