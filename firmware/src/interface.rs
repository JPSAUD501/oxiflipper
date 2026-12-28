// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys and time go in, and what the person sees, hears and feels comes out.

use core::{
    future::{Future, pending},
    mem::MaybeUninit,
    pin::pin,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use embassy_futures::select::{Either3, select3};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::{System, waits_for_modules_on};
use oxiflipper_design::{Key, Signal};
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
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
    calendar,
    display::{self, Display},
    feedback,
    header::{modules, serial::Which},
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

static TYPED: AtomicBool = AtomicBool::new(false);

/// A key or a letter came from a computer. It counts as use, also when no screen takes it.
#[expect(dead_code, reason = "no program on a computer types yet")]
pub fn typed() {
    TYPED.store(true, Relaxed);
}

static OPENED: signal::Signal<CriticalSectionRawMutex, bool> = signal::Signal::new();

/// Waits for whether a computer may find the command line on the cable. A device that starts locked says nothing before it
/// is open, so until the first answer there is none.
pub async fn opened() -> bool {
    OPENED.wait().await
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
    // Before the display, which waits several times until it is ready: to make this takes longer than any picture, and with
    // the first one in the same turn all other tasks would wait for both.
    let shell = shell();
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let mut keys = Keys::new(keys);
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    // One that was for an alarm is not for the shell when it comes up either.
    let mut taken = None::<Key>;
    // Whether the battery was low, and empty. The person hears of both, and nobody lets their screens come yet.
    let mut had = (false, false);
    // Whether a computer may find the command line.
    let mut is_open = false;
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
        let mut next = pin!(Timer::at(now + Duration::from_millis(pace.wait(millis(now), is_busy).into())));
        // The bus can be the card's for a while. The keys go on then, and what is drawn after it is the newest picture.
        while let Either3::First(mine) =
            select3(only_if(shell.is_due(), turn.as_mut()), only_if(contacts.is_at_rest(), keys.close()), next.as_mut())
                .await
        {
            if let Some(picture) = shell.picture() {
                defmt::unwrap!(display.show(mine, picture));
                trial.shows(Instant::now());
            }
            turn.set(bus.take());
        }
        now = Instant::now();
        trial.goes_on(now);

        let mut touch = contacts.read(keys.closed());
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
        if TYPED.swap(false, Relaxed) {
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
        if shell.is_open_to_the_cable() != is_open {
            is_open = !is_open;
            OPENED.signal(is_open);
        }
        modules::listen(waits_for_modules_on(shell.app()).map(Which::from));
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
