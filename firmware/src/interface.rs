// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use core::{
    future::{Future, pending},
    mem::MaybeUninit,
};

use embassy_futures::{
    select::{Either4, select4},
    yield_now,
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Key, Signal};
use oxiflipper_parts::{
    identity::Panel,
    keys::{BOUNCE, Contacts},
};
use oxiflipper_rescue::Mode;
use oxiflipper_services::battery::Notice;
use oxiflipper_ui::{
    Ending, SdCard, Settings, Shell, Told,
    oxi::ProblemCode,
    settings::{Clock, Hours},
};

use crate::{
    arena::Arena,
    calendar, display, feedback,
    keys::{self, Keys},
    light::{self, Wish},
    platform::condition,
    power,
    restart::restart,
    rooms::Rooms,
    shared::DisplayAndCard,
    trial::Trial,
    turns::Turns,
};

/// For as long as a contact bounces, in the time of the tasks.
const SETTLES: Duration = Duration::from_millis(BOUNCE as u64);

static TYPED: signal::Signal<CriticalSectionRawMutex, ()> = signal::Signal::new();

/// A key or a letter came from a computer. It counts as use, also when no screen takes it.
#[expect(dead_code, reason = "no program on a computer types yet")]
pub fn typed() {
    TYPED.signal(());
}

pub struct Wires {
    pub display: display::Wires,
    pub panel: Panel,
    pub bus: &'static Turns<DisplayAndCard>,
    pub keys: keys::Wires,
}

#[embassy_executor::task]
pub async fn run(wires: Wires) {
    let Wires { display, panel, bus, keys } = wires;
    display::start(display, bus, panel);
    let shell = shell();
    // To make it takes longer than any picture, and with the first one in the same turn all other tasks would wait for both.
    yield_now().await;
    let mut keys = Keys::new(keys);
    let (mut contacts, mut wish) = (Contacts::default(), Wish::default());
    // One that was for an alarm is not for the shell when it comes up either.
    let mut taken = None::<Key>;
    // Whether the battery was low, and empty. The person hears of both, and nobody lets their screens come yet.
    let mut had = (false, false);
    // When the shell was told the time, and when somebody looked at the contacts.
    let mut now = Instant::now();
    let mut looked = now;
    shell.start_up(millis(now));
    let mut trial = Trial::default();
    let mut has_drawn = false;
    loop {
        let new = Wish { color: shell.light(), is_display_lit: shell.is_lit() };
        if new != wish {
            wish = new;
            light::wish(wish);
        }
        if let Some(pattern) = shell.started() {
            feedback::play(pattern);
        }

        // One that is due waits for the display, and the keys go on meanwhile. What is drawn then is the newest picture.
        let rests = Duration::from_millis(shell.rests_for().into());
        let next = now + if shell.is_due() { SETTLES } else { rests };
        let next = if contacts.is_at_rest() { next } else { next.min(looked + SETTLES) };
        let came = select4(
            only_if(shell.is_due(), display::is_free()),
            only_if(contacts.is_at_rest(), keys.close()),
            TYPED.wait(),
            Timer::at(next),
        );
        let came = came.await;
        if let Either4::First(()) = came {
            if has_drawn {
                trial.shows(Instant::now());
            }
            if let Some(picture) = shell.picture() {
                display::show(picture).await;
                has_drawn = true;
            }
            continue;
        }
        now = Instant::now();
        trial.goes_on(now);

        let mut touch = None;
        if contacts.is_at_rest() || now >= looked + SETTLES {
            looked = now;
            touch = contacts.read(keys.closed());
        }
        match touch {
            Some((key, true)) => {
                // The shell does not hear of the key that ends an alarm.
                power::used(now);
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
        if let Either4::Third(()) = came {
            shell.typed(millis(now));
        }
        power::used(now.checked_sub(Duration::from_millis(shell.unused_for().into())).unwrap_or(Instant::MIN));
        // Nothing here writes to the flash yet, so the lock says that a wrong passcode could not be counted.
        if let Some(record) = shell.lock_to_keep() {
            shell.lock_is_kept(&record, false);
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
fn shell() -> &'static mut Shell<System<Rooms>> {
    let kept = calendar::system();
    let hours = if kept.has_twelve_hours() { Hours::H12 } else { Hours::H24 };
    let settings = Settings {
        sound: Some(true),
        is_left_handed: kept.is_left_handed(),
        clock: Clock { hours, ..Clock::default() },
        ..Settings::default()
    };
    let place = defmt::unwrap!(cortex_m::singleton!(: MaybeUninit<Shell<System<Rooms>>> = MaybeUninit::uninit()));
    let arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let shell = Shell::new_in(place, || System::new(Rooms(arena)), settings);
    shell.has.turn_off = true;
    // No area gets the card yet.
    shell.sd_card(SdCard::Missing);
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
