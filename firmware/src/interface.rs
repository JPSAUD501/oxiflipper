// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys, time and what the jobs say go in. What the person sees, hears and feels comes out, and what is to
//! be done.

use core::{
    future::{Future, pending},
    mem::MaybeUninit,
    pin::pin,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use embassy_futures::{
    select::{Either, Either4, select, select4},
    yield_now,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Key, Signal};
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_rescue::Mode;
use oxiflipper_services::battery::Notice;
use oxiflipper_ui::{SdCard, Shell};

use crate::{
    areas::{App, waits_for_modules_on},
    arena::Arena,
    beside::beside,
    calendar,
    card::Keeper,
    display::{self, Display},
    feedback,
    header::modules,
    keys::{self, Keys},
    light::{self, Wish},
    platform::{
        chosen::{self, Chosen, Keepers},
        condition,
        jobs::Foreman,
        presence::Presence,
        roles::Roles,
    },
    ports::store::Store,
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

pub struct Wires {
    pub display: display::Wires,
    pub panel: Panel,
    pub bus: &'static Turns<DisplayAndCard>,
    pub keys: keys::Wires,
}

/// Who hears of what the person does.
pub struct Around {
    pub foreman: &'static Foreman,
    pub settings: Keepers,
    pub keeper: &'static Keeper,
    pub roles: &'static Roles,
    pub arena: &'static Arena,
}

#[embassy_executor::task]
pub async fn run(wires: Wires, around: Around) {
    let Wires { display, panel, bus, keys } = wires;
    let Around { foreman, settings, keeper, roles, arena } = around;
    let store = settings.store;
    // Before the display, which waits several times until it is ready: to make this takes longer than any picture, and with
    // the first one in the same turn all other tasks would wait for both.
    let shell = shell(defmt::unwrap!(beside!(Shell<App>, arena)), arena, store);
    let mut chosen = Chosen::bring_back(shell, settings);
    let mut presence = Presence::new(roles, keeper);
    yield_now().await;
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let mut keys = Keys::new(keys);
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    // One that was for an alarm is not for the shell when it comes up either.
    let mut taken = None::<Key>;
    // Whether the battery was low, and empty. The person hears of both, and nobody lets their screens come yet.
    let mut had = (false, false);
    let mut now = Instant::now();
    shell.start_up(millis(now));
    // What the light said about the start ends here.
    light::wish(wish);
    let mut trial = Trial::default();
    let mut turn = pin!(bus.take());
    loop {
        chosen.look(shell);
        foreman.round(shell);
        presence.look(shell);

        let new = Wish::of(shell.says_now(), shell.is_lit());
        if new != wish {
            wish = new;
            light::wish(wish);
        }
        let started = shell.started();
        if let Some(pattern) = started {
            feedback::play(pattern);
        }

        // The colored light goes on by itself.
        let is_busy = wish.is_display_lit || wish.is_calling || started.is_some() || !contacts.is_at_rest();
        if !shell.is_due() {
            // A place in the line that nobody asks about any more would keep the card waiting.
            turn.set(bus.take());
        }
        let mut next = pin!(Timer::at(now + Duration::from_millis(pace.wait(millis(now), is_busy).into())));
        // The bus can be the card's for a while. The keys go on then, and what is drawn after it is the newest picture.
        let news = loop {
            // The keys go before the news, or a job with much to say would keep them waiting.
            let came = select4(
                only_if(shell.is_due(), turn.as_mut()),
                only_if(contacts.is_at_rest(), keys.close()),
                next.as_mut(),
                select(foreman.news(), only_if(!shell.is_locked(), chosen.news())),
            );
            let mine = match came.await {
                Either4::First(mine) => mine,
                Either4::Second(()) | Either4::Third(()) | Either4::Fourth(Either::Second(())) => break None,
                Either4::Fourth(Either::First(news)) => break Some(news),
            };
            if let Some(picture) = shell.picture() {
                defmt::unwrap!(display.show(mine, picture));
                trial.shows(Instant::now());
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
        trial.goes_on(now);

        let mut touch = contacts.read(keys.closed());
        if let Some((_, is_down)) = touch {
            store.key_pressed();
            feedback::key(is_down);
        }
        match touch {
            Some((key, true)) => {
                // The shell does not hear of the key that ends an alarm.
                power::used(now);
                light::wake();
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
        // Nobody keeps the record of the lock yet, so it says that a wrong passcode could not be counted.
        if let Some(record) = shell.lock_to_keep() {
            shell.lock_is_kept(&record, false);
        }
        modules::listen(waits_for_modules_on(shell.app()));
        look_at_the_device(shell);
        let power = power::known();
        let has = (power.is_low, power.empty != Notice::None);
        if has.0 && !had.0 || has.1 && !had.1 {
            feedback::play(Signal::Attention.pattern());
        }
        had = has;
        if shell.is_off() {
            // Nobody wants the job any more, and what was chosen last is written on the way out.
            foreman.round(shell);
            chosen.look(shell);
            power::turn_off();
        }
        if power::is_cut() {
            // A key turns it on again.
            while keys.closed() != 0 {
                Timer::after_millis(20).await;
            }
            keys.close().await;
            restart(Mode::Normal).await;
        }
    }
}

/// Made here and not in the task, which would need the room for a second one on the stack each time that it runs.
#[inline(never)]
fn shell(place: &'static mut MaybeUninit<Shell<App>>, arena: &'static Arena, store: &Store) -> &'static mut Shell<App> {
    let shell = Shell::new_in(place, || App::new(Rooms(arena)), chosen::first(store));
    (shell.has.volume, shell.has.light, shell.has.turn_off) = (true, true, true);
    // No area gets the card yet.
    shell.sd_card(SdCard::Missing);
    shell
}

/// Apart, because the text of the time is made in there.
#[inline(never)]
fn look_at_the_device(shell: &mut Shell<App>) {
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
